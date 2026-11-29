//! Composition root : câblage des trois couches et boucle principale.
//!
//! Rien de logique ici : la config vient de l'env, le four via HTTP (unique
//! passerelle), MQTT via rumqttc, et l'orchestrateur sérialise toutes les
//! requêtes HTTP (poll + commandes) pour respecter le gap imposé par le module
//! Wi-Fi du four. La boucle principale ne fait que réveiller l'orchestrateur :
//! tout le timing réel est de son ressort (temps injecté `Instant::now()`).

use four_bridge::application::orchestrator::Orchestrator;
use four_bridge::application::ports::EventSink;
use four_bridge::infrastructure::config::Config;
use four_bridge::infrastructure::discovery::Discovery;
use four_bridge::infrastructure::mqtt::{
    build_mqtt_options, spawn_command_listener, MqttEventSink, MqttTopics,
};
use four_bridge::infrastructure::oven_http::OvenHttpGateway;
use rumqttc::Client;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    // Première instruction : le niveau se règle via RUST_LOG (défaut info).
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    if let Err(e) = run() {
        log::error!("four-bridge : erreur fatale : {e:#}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let cfg = Config::from_env();
    let topics = MqttTopics::new(&cfg.base, &cfg.device_id);

    let gateway = Box::new(OvenHttpGateway::new(
        &cfg.oven_host,
        cfg.oven_port,
        &cfg.key,
        cfg.timeout_secs,
    ));

    let options = build_mqtt_options(
        &cfg.mqtt_host,
        cfg.mqtt_port,
        &cfg.device_id,
        cfg.mqtt_username.as_deref(),
        cfg.mqtt_password.as_deref(),
        &topics,
    );
    let (client, connection) = Client::new(options, 16);
    let sink = Box::new(MqttEventSink::new(client.clone(), topics.clone()));

    // Thread d'écoute MQTT : cmnd/# -> canal de commandes (jamais de HTTP ici).
    let (tx, rx) = mpsc::channel::<four_bridge::domain::commands::OvenCommand>();
    let _listener = spawn_command_listener(connection, client.clone(), topics.clone(), tx);

    // Annonce de présence + découverte Home Assistant (retain).
    sink.set_availability(true);
    Discovery::new(&cfg.discovery_prefix, &cfg.base, &cfg.device_id).publish_all(&client);

    let mut orchestrator = Orchestrator::new(
        gateway,
        sink,
        rx,
        cfg.poll_secs,
        cfg.request_gap_secs,
        cfg.write_retries,
    );

    log::info!(
        "four-bridge démarré : four={}:{} mqtt={}:{} base={} id={} poll={}s gap={}s write_retries={}",
        cfg.oven_host,
        cfg.oven_port,
        cfg.mqtt_host,
        cfg.mqtt_port,
        cfg.base,
        cfg.device_id,
        cfg.poll_secs,
        cfg.request_gap_secs,
        cfg.write_retries
    );

    loop {
        orchestrator.poll_command(Instant::now());
        orchestrator.maybe_poll(Instant::now());
        std::thread::sleep(Duration::from_millis(200));
    }
}
