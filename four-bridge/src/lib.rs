//! Bibliothèque four-bridge : domain, application, infrastructure.
//!
//! Permet de compiler/tester les couches indépendamment du binaire `main.rs`
//! (composition root) pendant l'implémentation parallèle des couches.

pub mod application;
pub mod domain;
pub mod infrastructure;
