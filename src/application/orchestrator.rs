//! Orchestrator: periodic state polling + serialized command execution.
//!
//! Central invariant: **no HTTP request to the oven** (poll or write) closer than
//! `request_gap_secs` apart. A single guard is enough: `last_request` is updated
//! after every real request, and `maybe_poll` only fires once the gap has elapsed.
//!
//! Time is injected (`now: Instant`) to stay testable without sleeps; sleeps
//! are the responsibility of `main.rs`.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::application::ports::{EventSink, OvenGateway, WriteResult};
use crate::domain::commands::{build_query, OvenCommand};
use crate::domain::status::enrich;

/// Number of consecutive read failures before going offline.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// Write pending retry after a transport error (timeout, connection
/// refused, unreadable response). A received response — even an unexpected one — is
/// never retried.
struct PendingRetry {
    query: String,
    /// Attempts left (in addition to the upcoming one).
    attempts_left: u32,
    /// Attempts already performed (for the final WriteResult and the logs).
    attempts_done: u32,
    /// The retry only fires at this time (gap since the failed attempt).
    eligible_at: Instant,
}

pub struct Orchestrator {
    gateway: Box<dyn OvenGateway>,
    sink: Box<dyn EventSink>,
    command_rx: Receiver<OvenCommand>,
    poll_secs: u64,
    request_gap_secs: u64,
    write_retries: u32,
    /// `None` = poll due immediately (first turn).
    next_poll: Option<Instant>,
    /// Last HTTP request sent to the oven (poll or write, success or failure):
    /// single queue imposed by the oven's Wi-Fi module.
    last_request: Option<Instant>,
    /// Write that failed with a transport error, pending retry (priority over the queue).
    pending_retry: Option<PendingRetry>,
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
        write_retries: u32,
    ) -> Self {
        Self {
            gateway,
            sink,
            command_rx,
            poll_secs,
            request_gap_secs,
            write_retries,
            next_poll: None,
            last_request: None,
            pending_retry: None,
            consecutive_failures: 0,
            offline: false,
        }
    }

    /// Publishes the state if `now` >= next poll (and if the gap since the last request
    /// has elapsed) ; goes offline after 3 consecutive failures, re-online on the first
    /// subsequent success.
    pub fn maybe_poll(&mut self, now: Instant) {
        if let Some(next) = self.next_poll {
            if now < next {
                return;
            }
        }
        if !self.request_gap_elapsed(now) {
            // Poll due but gap not elapsed: retry on the next loop turn.
            return;
        }

        // The attempt itself (success or failure) occupies the oven.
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
                // The error detail is logged on the infrastructure/main side.
                self.consecutive_failures += 1;
                if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES && !self.offline {
                    self.offline = true;
                    self.sink.set_availability(false);
                }
            }
        }
        self.next_poll = Some(now + Duration::from_secs(self.poll_secs));
    }

    /// If a write is pending retry, it takes priority over the queue
    /// (executed at `eligible_at`, never earlier) ; no new command is
    /// consumed while a retry is pending. Otherwise, if a command has
    /// arrived (`try_recv`), executes it: `build_query` -> `gateway.write` ->
    /// publication of the `WriteResult` (once, after success or exhausted
    /// retries). A write is an HTTP request: it pushes the
    /// next poll back by at least `request_gap_secs`, but adds no delay
    /// of its own (`next_poll = now`, re-poll as soon as the gap has elapsed).
    pub fn poll_command(&mut self, now: Instant) {
        if let Some(retry) = self.pending_retry.take() {
            if now < retry.eligible_at {
                // Retry not eligible yet: it keeps priority, the queue is not
                // consumed (no new command before it).
                self.pending_retry = Some(retry);
                return;
            }
            self.execute_write(retry.query, now, retry.attempts_done, retry.attempts_left);
            return;
        }

        let Ok(cmd) = self.command_rx.try_recv() else {
            return;
        };
        let query = build_query(&cmd);
        self.execute_write(query, now, 0, self.write_retries);
    }

    /// Attempts to write `query` ; on a transport error (and if attempts
    /// remain), schedules a retry at `now + request_gap_secs`. Any response
    /// — even BAD REQUEST or unexpected — is final: never a
    /// retry (an oven is never restarted by precaution).
    fn execute_write(
        &mut self,
        query: String,
        now: Instant,
        attempts_done: u32,
        retries_left: u32,
    ) {
        // The attempt itself (success or failure) occupies the oven.
        self.last_request = Some(now);
        self.next_poll = Some(now);
        match self.gateway.write(&query) {
            Ok(response) => {
                self.pending_retry = None;
                self.sink.publish_write_result(&WriteResult {
                    query,
                    response: Some(response),
                    error: None,
                    attempts: attempts_done + 1,
                });
            }
            Err(error) => {
                if retries_left > 0 {
                    log::warn!(
                        "write failed with a transport error (attempt {}/{}), retrying in {}s: {error}",
                        attempts_done + 1,
                        self.write_retries + 1,
                        self.request_gap_secs
                    );
                    self.pending_retry = Some(PendingRetry {
                        query,
                        attempts_left: retries_left - 1,
                        attempts_done: attempts_done + 1,
                        eligible_at: now + Duration::from_secs(self.request_gap_secs),
                    });
                } else {
                    let attempts = attempts_done + 1;
                    log::warn!("write abandoned after {attempts} attempt(s): {error}");
                    self.pending_retry = None;
                    self.sink.publish_write_result(&WriteResult {
                        query,
                        response: None,
                        error: Some(format!("abandoned after {attempts} attempt(s): {error}")),
                        attempts,
                    });
                }
            }
        }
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

    /// Test gateway: predetermined results, no network access.
    /// `write_script` replays a sequence of write results
    /// (one per call, then falls back to `write_result`).
    struct MockGateway {
        read_result: Mutex<Result<Value, String>>,
        reads: AtomicUsize,
        writes: Mutex<Vec<String>>,
        write_result: Mutex<Result<String, String>>,
        write_script: Mutex<Vec<Result<String, String>>>,
    }

    impl MockGateway {
        fn ok_status(value: Value) -> Self {
            Self {
                read_result: Mutex::new(Ok(value)),
                reads: AtomicUsize::new(0),
                writes: Mutex::new(Vec::new()),
                write_result: Mutex::new(Ok("OK".to_string())),
                write_script: Mutex::new(Vec::new()),
            }
        }

        fn failing() -> Self {
            Self {
                read_result: Mutex::new(Err("oven unreachable".to_string())),
                reads: AtomicUsize::new(0),
                writes: Mutex::new(Vec::new()),
                write_result: Mutex::new(Ok("OK".to_string())),
                write_script: Mutex::new(Vec::new()),
            }
        }

        /// Sequence of write results: each call to `write` consumes
        /// the next item (Ok = oven response, Err = transport error).
        fn with_write_script(script: Vec<Result<String, String>>) -> Self {
            let gw = Self::ok_status(json!({"TempRead": 21}));
            *gw.write_script.lock().unwrap() = script;
            gw
        }

        fn read_count(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }

        fn writes(&self) -> Vec<String> {
            self.writes.lock().unwrap().clone()
        }

        fn set_read_failing(&self) {
            *self.read_result.lock().unwrap() = Err("oven unreachable".to_string());
        }

        fn set_read_ok(&self, value: Value) {
            *self.read_result.lock().unwrap() = Ok(value);
        }

        fn set_write_failing(&self) {
            *self.write_result.lock().unwrap() = Err("write refused".to_string());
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
            let mut script = self.write_script.lock().unwrap();
            let scripted = if script.is_empty() {
                None
            } else {
                Some(script.remove(0))
            };
            drop(script);
            match scripted {
                Some(result) => result.map_err(anyhow::Error::msg),
                None => match &*self.write_result.lock().unwrap() {
                    Ok(response) => Ok(response.clone()),
                    Err(error) => Err(anyhow::anyhow!(error.clone())),
                },
            }
        }
    }

    /// Test sink: records everything, publishes nowhere.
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

    // The orchestrator takes ownership of the Boxes: the Arc<T> implementations
    // let us keep handles for the assertions after construction.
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

    /// poll_secs=5, request_gap_secs=15: allows building a turn where the poll is
    /// due but the gap has not elapsed (the interesting case for the single-queue invariant).
    /// write_retries=0: the basic tests publish the error immediately.
    fn harness(gateway: MockGateway) -> Harness {
        harness_with_retries(gateway, 0)
    }

    fn harness_with_retries(gateway: MockGateway, write_retries: u32) -> Harness {
        let gateway = std::sync::Arc::new(gateway);
        let sink = std::sync::Arc::new(MockSink::default());
        let (tx, rx) = mpsc::channel::<OvenCommand>();
        let orchestrator = Orchestrator::new(
            Box::new(gateway.clone()),
            Box::new(sink.clone()),
            rx,
            5,
            15,
            write_retries,
        );
        Harness {
            gateway,
            sink,
            tx,
            orchestrator,
        }
    }

    #[test]
    fn poll_publishes_enriched_status() {
        // Real module shape: fields nested under "statusForno", published flat.
        let mut h = harness(MockGateway::ok_status(
            json!({"statusForno": {"Program": 7, "TempRead": 21}}),
        ));
        h.orchestrator.maybe_poll(Instant::now());

        assert_eq!(h.gateway.read_count(), 1);
        assert_eq!(h.sink.statuses().len(), 1);
        assert_eq!(h.sink.statuses()[0]["ProgramName"], "Red meats & game");
        assert_eq!(h.sink.statuses()[0]["TempRead"], 21);
        assert_eq!(h.sink.statuses()[0].get("statusForno"), None);
        // Online from the start: no availability transition.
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

        // Poll due (t0+10 > t0+5) but gap not elapsed (10 s < 15 s): skipped.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(10));
        assert_eq!(h.gateway.read_count(), 1);

        // Gap elapsed: the expected poll finally fires.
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
            "no offline before 3 failures"
        );

        h.orchestrator.maybe_poll(t0 + Duration::from_secs(40));
        assert_eq!(
            h.sink.availability(),
            vec![false],
            "offline on the 3rd failure"
        );

        // The 4th failure does not republish offline.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(60));
        assert_eq!(h.sink.availability(), vec![false]);

        // First success after going offline: re-online + status published.
        h.gateway.set_read_ok(json!({"TempRead": 21}));
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(80));
        assert_eq!(h.sink.availability(), vec![false, true]);
        assert_eq!(h.sink.statuses().len(), 1);

        // Subsequent failures do not immediately re-trigger offline.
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
                attempts: 1,
            }]
        );
        assert!(h.sink.statuses().is_empty());
    }

    #[test]
    fn write_error_with_no_retries_left_is_published_immediately() {
        // write_retries=0 (default harness): transport error -> no retry,
        // WriteResult published immediately with the "abandoned" detail.
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.gateway.set_write_failing();
        h.tx.send(OvenCommand::Stop).unwrap();

        h.orchestrator.poll_command(Instant::now());

        assert_eq!(h.gateway.writes(), vec!["Write=1&StartStop=0".to_string()]);
        let results = h.sink.write_results();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].response, None);
        assert_eq!(
            results[0].error.as_deref(),
            Some("abandoned after 1 attempt(s): write refused")
        );
        assert_eq!(results[0].attempts, 1);
    }

    // ---- Retry scenarios (write_retries > 0) ----

    #[test]
    fn transport_error_then_success_at_retry_publishes_single_success() {
        // Transport error on the 1st attempt, success on the retry: a single WriteResult
        // (success), and the retry only fires after the gap.
        let mut h = harness_with_retries(
            MockGateway::with_write_script(vec![
                Err("connection refused".to_string()),
                Ok("OK".to_string()),
            ]),
            2,
        );
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.poll_command(t0);
        assert_eq!(h.gateway.writes().len(), 1, "1st attempt");
        assert!(
            h.sink.write_results().is_empty(),
            "no WriteResult while the retry is pending"
        );

        // Before the gap: no new attempt.
        h.orchestrator.poll_command(t0 + Duration::from_secs(10));
        assert_eq!(h.gateway.writes().len(), 1, "retry pas avant le gap");

        // Retry after the gap: single final success.
        h.orchestrator.poll_command(t0 + Duration::from_secs(15));
        assert_eq!(h.gateway.writes().len(), 2);
        assert_eq!(
            h.sink.write_results(),
            vec![WriteResult {
                query: "Write=1&StartStop=0".to_string(),
                response: Some("OK".to_string()),
                error: None,
                attempts: 2,
            }]
        );
    }

    #[test]
    fn retries_exhausted_publishes_single_error_and_stops() {
        // 2 configured retries + initial attempt = 3 attempts max ;
        // 3 failures -> a single error WriteResult, then nothing more.
        let mut h = harness_with_retries(
            MockGateway::with_write_script(vec![
                Err("timeout".to_string()),
                Err("connection refused".to_string()),
                Err("unreadable response".to_string()),
            ]),
            2,
        );
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.poll_command(t0); // attempt 1
        h.orchestrator.poll_command(t0 + Duration::from_secs(15)); // attempt 2
        h.orchestrator.poll_command(t0 + Duration::from_secs(30)); // attempt 3

        assert_eq!(h.gateway.writes().len(), 3);
        assert_eq!(
            h.sink.write_results().len(),
            1,
            "a single final WriteResult"
        );
        let result = &h.sink.write_results()[0];
        assert_eq!(result.response, None);
        assert_eq!(
            result.error.as_deref(),
            Some("abandoned after 3 attempt(s): unreadable response")
        );
        assert_eq!(result.attempts, 3);

        // Attempts exhausted: no more writes, no more publications.
        h.orchestrator.poll_command(t0 + Duration::from_secs(45));
        h.orchestrator.poll_command(t0 + Duration::from_secs(60));
        assert_eq!(h.gateway.writes().len(), 3);
        assert_eq!(h.sink.write_results().len(), 1);
    }

    #[test]
    fn received_response_is_never_retried_even_if_unexpected() {
        // BAD REQUEST is a RESPONSE: no retry, immediate publication.
        let mut h = harness_with_retries(
            MockGateway::with_write_script(vec![Ok("BAD REQUEST".to_string())]),
            2,
        );
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.poll_command(t0);
        h.orchestrator.poll_command(t0 + Duration::from_secs(15));
        h.orchestrator.poll_command(t0 + Duration::from_secs(30));

        assert_eq!(h.gateway.writes().len(), 1, "a response = never retried");
        assert_eq!(
            h.sink.write_results(),
            vec![WriteResult {
                query: "Write=1&StartStop=0".to_string(),
                response: Some("BAD REQUEST".to_string()),
                error: None,
                attempts: 1,
            }]
        );
    }

    #[test]
    fn pending_retry_has_priority_over_queued_command() {
        // The retry of an in-flight command goes before a new queued command:
        // nothing is consumed until the retry has been executed.
        let mut h = harness_with_retries(
            MockGateway::with_write_script(vec![
                Err("connection refused".to_string()),
                Ok("OK".to_string()),
            ]),
            1,
        );
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.poll_command(t0); // failed attempt 1 -> pending_retry
        assert_eq!(h.gateway.writes().len(), 1);

        // New command queued while waiting for the retry.
        h.tx.send(OvenCommand::Raw("Write=1&TempSet=1000".to_string()))
            .unwrap();

        // Retry not eligible yet: the queue is not consumed.
        h.orchestrator.poll_command(t0 + Duration::from_secs(1));
        assert_eq!(h.gateway.writes().len(), 1);

        // Retry eligible: it runs BEFORE the queued command.
        h.orchestrator.poll_command(t0 + Duration::from_secs(15));
        assert_eq!(
            h.gateway.writes(),
            vec![
                "Write=1&StartStop=0".to_string(),
                "Write=1&StartStop=0".to_string(),
            ],
            "the retry runs before the new command"
        );

        // The queued command only runs afterwards (next turn, gap OK).
        h.orchestrator.poll_command(t0 + Duration::from_secs(16));
        assert_eq!(
            h.gateway.writes(),
            vec![
                "Write=1&StartStop=0".to_string(),
                "Write=1&StartStop=0".to_string(),
                "Write=1&TempSet=1000".to_string(),
            ]
        );
    }

    #[test]
    fn write_forces_immediate_repoll_but_respects_gap() {
        let mut h = harness(MockGateway::ok_status(json!({"TempRead": 21})));
        h.tx.send(OvenCommand::Stop).unwrap();
        let t0 = Instant::now();

        h.orchestrator.maybe_poll(t0); // initial poll, last_request = t0, next_poll = t0+5
        h.orchestrator.poll_command(t0 + Duration::from_secs(1)); // write, next_poll = t0+1
        assert_eq!(h.gateway.read_count(), 1);

        // "Immediate" re-poll but blocked by the gap after the write.
        h.orchestrator.maybe_poll(t0 + Duration::from_secs(2));
        assert_eq!(h.gateway.read_count(), 1, "gap not elapsed after the write");

        // As soon as the gap has elapsed, the poll fires again (next_poll = t0+1 is past).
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
