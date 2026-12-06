//! Composition root: wiring of the three layers and the main loop.
//!
//! No logic here: config comes from the env, the oven over HTTP (single
//! gateway), MQTT via rumqttc, and the orchestrator serializes all HTTP
//! requests (poll + commands) to respect the gap imposed by the oven's
//! Wi-Fi module. The main loop only wakes the orchestrator up:
//! all real timing is its responsibility (injected time `Instant::now()`).

use crust::application::orchestrator::Orchestrator;
use crust::application::ports::EventSink;
use crust::infrastructure::{
    arp,
    config::Config,
    discovery::Discovery,
    mqtt::{build_mqtt_options, spawn_command_listener, MqttEventSink, MqttTopics},
    oven_http::OvenHttpGateway,
};
use rumqttc::Client;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    // First statement: the level is set via RUST_LOG (default info).
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    if let Err(e) = run() {
        log::error!("crust: fatal error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let cfg = Config::from_env();
    let topics = MqttTopics::new(&cfg.base, &cfg.device_id);

    // MAC-based relocation: the oven's module ignores its DHCP reservation
    // and drifts across the subnet; the gateway re-resolves it from the
    // kernel ARP table on transport errors.
    let resolver = cfg
        .oven_mac
        .as_deref()
        .map(|mac| arp::ArpResolver::new(&cfg.oven_host, mac, cfg.oven_port));

    let gateway = Box::new(OvenHttpGateway::with_resolver(
        &cfg.oven_host,
        cfg.oven_port,
        &cfg.key,
        cfg.timeout_secs,
        resolver,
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

    // MQTT listener thread: cmnd/# -> command channel (never any HTTP here).
    let (tx, rx) = mpsc::channel::<crust::domain::commands::OvenCommand>();
    let _listener = spawn_command_listener(connection, client.clone(), topics.clone(), tx);

    // Availability announcement + Home Assistant discovery (retain).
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
        "crust started: oven={}:{} (mac: {}) mqtt={}:{} base={} id={} poll={}s gap={}s write_retries={}",
        cfg.oven_host,
        cfg.oven_port,
        cfg.oven_mac.as_deref().unwrap_or("none"),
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
