//! Starting a draft, reading the server's launch settings, and creating the box.

use super::{Catalog, ManagerAccess, NewBox, Update};
use crate::api::Api;
use crate::app::Msg;
use crate::client::ClientError;
use crate::cx::Cx;
use crate::model::Sandbox;
use rune::TextEdit;

impl NewBox {
    /// A draft for `host`, keeping `old`'s repository and prompt. Its launch settings are read
    /// when the computer is connected; `ticket` names this draft among the ones that came before.
    pub fn begin(cx: &mut Cx, host: &str, ticket: u64, old: Option<&NewBox>) -> NewBox {
        let generation = cx.host(host).filter(|h| h.connection().is_connected()).map(|h| h.generation());
        let mut draft = NewBox {
            host: host.into(),
            generation,
            ticket,
            repository: old.map_or_else(|| TextEdit::new(""), |d| TextEdit::new(&d.repository.text)),
            prompt: old.map_or_else(|| TextEdit::new(""), |d| TextEdit::new(&d.prompt.text)),
            catalog: Catalog::default(),
            pool: String::new(),
            harness: String::new(),
            manager: ManagerAccess::Default,
            secrets: Vec::new(),
            next_secret: 0,
            show_secrets: false,
            show_resources: false,
            loading: false,
            creating: false,
            error: None,
        };
        let Some(generation) = generation else { return draft };
        let Some(h) = cx.host(host) else { return draft };
        let Some(project) = h.project_id().map(str::to_owned) else { return draft };
        let (host, client) = (h.id().to_owned(), h.transport().clone());
        draft.loading = true;
        cx.spawn(move || {
            let result = (|| {
                let api = Api::new(client, project.clone());
                let mut catalog =
                    Catalog { harness_configs: api.harnesses().map_err(ClientError::from)?, ..Default::default() };
                let placement = api.default_project().map_err(ClientError::from)?;
                if placement.id.as_deref() != Some(project.as_str()) {
                    return Err(ClientError::new("The default project changed. Reconnect before creating a task."));
                }
                catalog.default_harness_id = placement.default_harness_config_id;
                catalog.default_pool_id = placement.default_pool_id;
                match api.pool_resources::<Catalog>(None) {
                    Ok(pools) => {
                        catalog.pools = pools.pools;
                        catalog.default_pool_id = catalog.default_pool_id.or(pools.default_pool_id);
                    }
                    Err(e) => catalog.pool_error = Some(e.message().to_owned()),
                }
                Ok(catalog)
            })();
            Msg::NewBox(Update::Catalog { ticket, host, generation, result })
        });
        draft
    }

    /// The computer's connection is not the one this draft was started on.
    pub fn host_changed(&self, cx: &Cx) -> bool {
        let generation = cx.host(&self.host).filter(|h| h.connection().is_connected()).map(|h| h.generation());
        self.generation != generation
    }

    /// Asks the server to create the box, unless something still blocks it.
    pub fn create(&mut self, cx: &mut Cx, pool_change_pending: bool) {
        if self.create_blocker(&cx.view(), pool_change_pending).is_some() {
            return;
        }
        let Some(h) = cx.host(&self.host) else { return };
        let Some(api) = h.api() else { return };
        let (ticket, host, generation, server) = (self.ticket, h.id().to_owned(), h.generation(), h.server_key());
        let manager = self.manager(&cx.view());
        let Ok(payload) = self.secret_payload() else { return };
        let new = crate::api::NewBox {
            harness: Some(self.harness.clone()),
            pool: self.destination().map(str::to_string),
            repository: Some(self.repository.text.trim().into()),
            prompt: Some(self.prompt.text.clone()),
            discobox_api: manager.then_some(true),
            payload,
            ..Default::default()
        };
        self.creating = true;
        self.error = None;
        cx.spawn(move || {
            let result = api.boxes().create(new).map(Box::new).map_err(ClientError::from);
            Msg::NewBox(Update::Created { ticket, host, generation, server, manager, result })
        });
    }

    /// Takes in an answer. The box a successful creation made is handed back for the window to
    /// show; everything else stays in the draft.
    pub fn apply(&mut self, update: Update) -> Option<(String, Box<Sandbox>)> {
        match update {
            Update::Catalog { result, .. } => {
                self.loading = false;
                match result {
                    Ok(catalog) => {
                        self.pool = catalog.default_pool_id.clone().unwrap_or_default();
                        self.harness = catalog
                            .harness_configs
                            .iter()
                            .find(|h| h.id == self.harness && h.configured())
                            .or_else(|| {
                                catalog
                                    .harness_configs
                                    .iter()
                                    .find(|h| Some(&h.id) == catalog.default_harness_id.as_ref() && h.configured())
                            })
                            .or_else(|| catalog.harness_configs.iter().find(|h| h.configured()))
                            .map(|h| h.id.clone())
                            .unwrap_or_default();
                        self.catalog = catalog;
                    }
                    Err(e) => self.error = Some(e.message),
                }
                None
            }
            Update::Created { host, result, .. } => {
                self.creating = false;
                match result {
                    Ok(box_) => return Some((host, box_)),
                    Err(e) => self.error = Some(e.message),
                }
                None
            }
        }
    }
}
