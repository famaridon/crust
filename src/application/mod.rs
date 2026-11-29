//! Couche application : cas d'usage du bridge (poll périodique + exécution des commandes).
//!
//! Le temps est injecté (`now: Instant`) : aucun sleep, aucun `Instant::now()` ici ;
//! la boucle réelle et les temporisations restent dans `main.rs`.

pub mod orchestrator;
pub mod ports;
