//! Orchestrateur : poll périodique de l'état + exécution sérialisée des commandes.
//!
//! Invariant central : **aucune requête HTTP au four** (poll ou écriture) à moins de
//! `request_gap_secs` d'intervalle. Un seul garde-fou suffit : `last_request` est mis à
//! jour après chaque requête réelle, et `maybe_poll` ne part que si le gap est écoulé.
//!
//! Le temps est injecté (`now: Instant`) pour rester testable sans sleep ; les sleeps
//! sont du ressort de `main.rs`.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::application::ports::{EventSink, OvenGateway, WriteResult};
use crate::domain::commands::{build_query, OvenCommand};
use crate::domain::status::enrich;

/// Nombre d'échecs consécutifs de lecture avant de basculer en offline.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

pub struct Orchestrator {
    gateway: Box<dyn OvenGateway>,
    sink: Box<dyn EventSink>,
    command_rx: Receiver<OvenCommand>,
    poll_secs: u64,
    request_gap_secs: u64,
    /// `None` = poll dû immédiatement (premier tour).
    next_poll: Option<Instant>,
    /// Dernière requête HTTP envoyée au four (poll ou écriture, succès ou échec) :
    /// file unique imposée par le module Wi-Fi du four.
    last_request: Option<Instant>,
    consecutive_failures: u32,
    offline: bool,
}

impl Orchestrator {
    pub fn new(
        gateway: Box<dyn OvenGateway>,
        sink: Box<dyn EventSink>,
        command_rx: Receiver<OvenCommand>,
        poll_secs: u64,
        request_gap_secs: u64,
    ) -> Self {
        Self {
            gateway,
            sink,
            command_rx,
            poll_secs,
            request_gap_secs,
            next_poll: None,
            last_request: None,
            consecutive_failures: 0,
            offline: false,
        }
    }

    /// Publie l'état si `now` >= prochain poll (et si le gap depuis la dernière requête
    /// est écoulé) ; passe en offline après 3 échecs consécutifs, re-online au premier
    /// succès suivant.
    pub fn maybe_poll(&mut self, now: Instant) {
        if let Some(next) = self.next_poll {
            if now < next {
                return;
            }
        }
        if !self.request_gap_elapsed(now) {
            // Poll dû mais gap non écoulé : on réessaie au prochain tour de boucle.
            return;
        }

        // La tentative elle-même (succès ou échec) occupe le four.
        self.last_request = Some(now);
        match self.gateway.read_status() {
            Ok(value) => {
                self.consecutive_failures = 0;
                let status = enrich(value);
                self.sink.publish_status(&status);
                if self.offline {
                    self.offline = false;
                    self.sink.set_availability(true);
                }
            }
            Err(_error) => {
                // Le détail de l'erreur est loggué côté infrastructure/main.
                self.consecutive_failures += 1;
                if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES && !self.offline {
                    self.offline = true;
                    self.sink.set_availability(false);
                }
            }
        }
        self.next_poll = Some(now + Duration::from_secs(self.poll_secs));
    }

    /// Si une commande est arrivée (`try_recv`), l'exécute : `build_query` ->
    /// `gateway.write` -> publication du `WriteResult`. Une écriture est une requête
    /// HTTP : elle repousse le prochain poll à au moins `request_gap_secs`, mais
    /// n'ajoute pas de délai propre (`next_poll = now`, re-poll dès le gap écoulé).
    pub fn poll_command(&mut self, now: Instant) {
        let Ok(cmd) = self.command_rx.try_recv() else {
            return;
        };
        let query = build_query(&cmd);
        let result = match self.gateway.write(&query) {
            Ok(response) => WriteResult {
                query: query.clone(),
                response: Some(response),
                error: None,
            },
            Err(error) => WriteResult {
                query: query.clone(),
                response: None,
                error: Some(error.to_string()),
            },
        };
        self.sink.publish_write_result(&result);
        self.last_request = Some(now);
        self.next_poll = Some(now);
    }

    fn request_gap_elapsed(&self, now: Instant) -> bool {
        match self.last_request {
            None => true,
            Some(last) => now.duration_since(last) >= Duration::from_secs(self.request_gap_secs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::status::OvenStatus;
    use serde_json::json;
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc, Mutex};

    /// Gateway de test : résultats prédéterminés, aucun accès réseau.
    struct MockGateway {
        read_result: Mutex<Result<Value, String>>,
        reads: AtomicUsize,
        writes: Mutex<Vec<String>>,
        write_result: Mutex<Result<String, String>>,
    }

    impl MockGateway {
        fn ok_status(value: Value) -> Self {
            Self {
                read_result: Mutex::new(Ok(value)),
                reads: AtomicUsize::new(0),
                writes: Mutex::new(Vec::new()),
                write_result: Mutex::new(Ok("OK".to_string())),
            }
        }

        fn failing() -> Self {
            Self {
                read_result: Mutex::new(Err("four injoignable".to_string())),
                reads: AtomicUsize::new(0),
                writes: Mutex::new(Vec::new()),
                write_result: Mutex::new(Ok("OK".to_string())),
            }
        }

        fn read_count(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }

        fn writes(&self) -> Vec<String> {
            self.writes.lock().unwrap().clone()
        }

        fn set_read_failing(&self) {
            *self.read_result.lock().unwrap() = Err("four injoignable".to_string());
        }

        fn set_read_ok(&self, value: Value) {
            *self.read_result.lock().unwrap() = Ok(value);
        }

        fn set_write_failing(&self) {
            *self.write_result.lock().unwrap() = Err("écriture refusée".to_string());
        }
    }

    impl OvenGateway for MockGateway {
        fn read_status(&self) -> anyhow::Result<Value> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            match &*self.read_result.lock().unwrap() {
                Ok(value) => Ok(value.clone()),
                Err(error) => Err(anyhow::anyhow!(error.clone())),
            }
        }

        fn write(&self, query: &str) -> anyhow::Result<String> {
            self.writes.lock().unwrap().push(query.to_string());
            match &*self.write_result.lock().unwrap() {
                Ok(response) => Ok(response.clone()),
                Err(error) => Err(anyhow::anyhow!(error.clone())),
            }
        }
    }

    /// Sink de test : enregistre tout, ne publie nulle part.
    #[derive(Default)]
    struct MockSink {
        statuses: Mutex<Vec<Value>>,
        write_results: Mutex<Vec<WriteResult>>,
        availability: Mutex<Vec<bool>>,
    }

    impl MockSink {
        fn statuses(&self) -> Vec<Value> {
            self.statuses.lock().unwrap().clone()
        }

        fn write_results(&self) -> Vec<WriteResult> {
            self.write_results.lock().unwrap().clone()
        }

        fn availability(&self) -> Vec<bool> {
            self.availability.lock().unwrap().clone()
        }
    }

    impl EventSink for MockSink {
        fn publish_status(&self, status: &OvenStatus) {
            self.statuses.lock().unwrap().push(status.value.clone());
        }

        fn publish_write_result(&self, result: &WriteResult) {
            self.write_results.lock().unwrap().push(result.clone());
        }

        fn set_availability(&self, online: bool) {
            self.availability.lock().unwrap().push(online);
        }
    }

    // L'orchestrateur prend possession des Box : les implémentations pour Arc<T>
    // permettent de garder des handles pour les assertions après construction.
    impl OvenGateway for Arc<MockGateway> {
        fn read_status(&self) -> anyhow::Result<Value> {
            (**self).read_status()
        }

        fn write(&self, query: &str) -> anyhow::Result<String> {
            (**self).write(query)
        }
    }

    impl EventSink for Arc<MockSink> {
        fn publish_status(&self, status: &OvenStatus) {
            (**self).publish_status(status);
        }

        fn publish_write_result(&self, result: &WriteResult) {
            (**self).publish_write_result(result);
        }

        fn set_availability(&self, online: bool) {
            (**self).set_availability(online);
        }
    }

    struct Harness {
        gateway: std::sync::Arc<MockGateway>,
        sink: std::sync::Arc<MockSink>,
        tx: mpsc::Sender<OvenCommand>,
        orchestrator: Orchestrator,
    }

    /// poll_secs=5, request_gap_secs=15 : permet de fabriquer un tour où le poll est
    /// dû mais le gap non écoulé (le cas intéressant pour l'invariant de file unique).
    fn harness(gateway: MockGateway) -> Harness {
        let gateway = std::sync::Arc::new(gateway);
        let sink = std::sync::Arc::new(MockSink::default());
        let (tx, rx) = mpsc::channel::<OvenCommand>();
        let orchestrator =
            Orchestrator::new(Box::new(gateway.clone()), Box::new(sink.clone()), rx, 5, 15);
        Harness {
            gateway,
            sink,
            tx,
            orchestrator,
        }
    }

    #[test]
    fn poll_publishes_enriched_status() {
        let mut h = harness(MockGateway::ok_status(
            json!({"Program": 7, "TempRead": 21}),
        ));
        h.orchestrator.maybe_poll(Instant::now());

        assert_eq!(h.gateway.read_count(), 1);
        assert_eq!(h.sink.statuses().len(), 1);
        assert_eq!(
            h.sink.statuses()[0]["ProgramName"],
            "Viandes rouges gibiers"
        );
        // En ligne au départ : aucune bascule de disponibilité.
        assert!(h.sink.availability().is_empty());
    }

    #[test]
    fn poll_before_next_poll_is_ignored() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        let t0 = Instant::now();
        h.orchestrator.maybe_poll(t0);
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(4)); // < poll_secs=5

        assert_eq!(h.gateway.read_count(), 1);
        assert_eq!(h.sink.statuses().len(), 1);
    }

    #[test]
    fn gap_is_respected_poll_skipped_if_too_soon() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        let t0 = Instant::now();
        h.orchestrator.maybe_poll(t0); // next_poll = t0+5, last_request = t0

        // Poll dû (t0+10 > t0+5) mais gap non écoulé (10 s < 15 s) : sauté.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(10));
        assert_eq!(h.gateway.read_count(), 1);

        // Gap écoulé : le poll attendu part enfin.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(15));
        assert_eq!(h.gateway.read_count(), 2);
    }

    #[test]
    fn offline_after_three_consecutive_failures_then_reonline() {
        let mut h = harness(MockGateway::failing());
        let t0 = Instant::now();

        h.orchestrator.maybe_poll(t0);
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(20));
        assert!(
            h.sink.availability().is_empty(),
            "pas d'offline avant 3 échecs"
        );

        h.orchestrator.maybe_poll(t0 + Duration::from_secs(40));
        assert_eq!(h.sink.availability(), vec![false], "offline au 3e échec");

        // Le 4e échec ne republie pas offline.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(60));
        assert_eq!(h.sink.availability(), vec![false]);

        // Premier succès après l'offline : re-online + statut publié.
        h.gateway.set_read_ok(json!({"TempRead": 21}));
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(80));
        assert_eq!(h.sink.availability(), vec![false, true]);
        assert_eq!(h.sink.statuses().len(), 1);

        // Les échecs suivants ne requalifient pas immédiatement en offline.
        h.gateway.set_read_failing();
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(100));
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(120));
        assert_eq!(h.sink.availability(), vec![false, true]);
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(140));
        assert_eq!(h.sink.availability(), vec![false, true, false]);
    }

    #[test]
    fn command_is_executed_and_result_published() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.tx.send(OvenCommand::Start {
            selettore: 7,
            program: 8,
            temp_c: Some(180.0),
            time_s: 3600,
            delay_min: 0,
        })
        .unwrap();

        let t0 = Instant::now();
        h.orchestrator.poll_command(t0);

        assert_eq!(
            h.gateway.writes(),
            vec!["Write=1&Selettore=7&Program=8&TempSet=1800&TimeProgr=3600&DelayStart=0&RecipeId=NULL&RecipeStep=0&StartStop=1".to_string()]
        );
        assert_eq!(
            h.sink.write_results(),
            vec![WriteResult {
                query: "Write=1&Selettore=7&Program=8&TempSet=1800&TimeProgr=3600&DelayStart=0&RecipeId=NULL&RecipeStep=0&StartStop=1".to_string(),
                response: Some("OK".to_string()),
                error: None,
            }]
        );
        assert!(h.sink.statuses().is_empty());
    }

    #[test]
    fn write_error_is_published_as_error() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.gateway.set_write_failing();
        h.tx.send(OvenCommand::Stop).unwrap();

        h.orchestrator.poll_command(Instant::now());

        assert_eq!(h.gateway.writes(), vec!["Write=1&StartStop=0".to_string()]);
        let results = h.sink.write_results();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].response, None);
        assert_eq!(results[0].error.as_deref(), Some("écriture refusée"));
    }

    #[test]
    fn write_forces_immediate_repoll_but_respects_gap() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.maybe_poll(t0); // poll initial, last_request = t0, next_poll = t0+5
        h.orchestrator.poll_command(t0 + Duration::from_secs(1)); // écriture, next_poll = t0+1
        assert_eq!(h.gateway.read_count(), 1);

        // Re-poll "immédiat" mais bloqué par le gap après l'écriture.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(2));
        assert_eq!(h.gateway.read_count(), 1, "gap non écoulé après l'écriture");

        // Dès que le gap est écoulé, le poll repart (next_poll = t0+1 est dépassé).
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(16));
        assert_eq!(h.gateway.read_count(), 2);
    }

    #[test]
    fn no_command_is_a_noop() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.orchestrator.poll_command(Instant::now());

        assert!(h.gateway.writes().is_empty());
        assert!(h.sink.write_results().is_empty());
        assert!(h.sink.statuses().is_empty());
        assert!(h.sink.availability().is_empty());
    }
}
