//! Ports (interfaces) de la couche application, implémentés par l'infrastructure.

use crate::domain::status::OvenStatus;

/// Accès au four (implémenté en réel par HTTP dans `infrastructure::oven_http`).
pub trait OvenGateway: Send {
    /// Lit l'état brut du four (JSON).
    fn read_status(&self) -> anyhow::Result<serde_json::Value>;
    /// Écrit une query claire (le chiffrement est du ressort de l'implémentation)
    /// et renvoie la réponse brute du four.
    fn write(&self, query: &str) -> anyhow::Result<String>;
}

/// Résultat d'une écriture, publié tel quel sur `write_result` (une seule fois
/// par commande, après succès ou épuisement des retries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteResult {
    pub query: String,
    pub response: Option<String>,
    pub error: Option<String>,
    /// Nombre total de tentatives effectuées pour cette commande (initiale + retries).
    pub attempts: u32,
}

/// Sortie des événements (implémenté en réel par MQTT dans `infrastructure::mqtt`).
pub trait EventSink: Send {
    fn publish_status(&self, status: &OvenStatus);
    fn publish_write_result(&self, result: &WriteResult);
    fn set_availability(&self, online: bool);
}
