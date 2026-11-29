//! Couche domaine : codec simply-Fi, commandes du four, état enrichi, programmes.
//!
//! Tout est pur (aucun I/O) et testé par des tests unitaires sans accès réseau/matériel.

pub mod codec;
pub mod commands;
pub mod programs;
pub mod status;
