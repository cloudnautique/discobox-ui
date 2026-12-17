use super::*;
use rune::TextEdit;

pub struct Review {
    pub(super) id: u64,
    pub(super) generation: u64,
    pub(super) item: Item,
    pub(super) context: Value,
    pub(super) loading: bool,
    pub(super) busy: bool,
    pub(super) resolved: bool,
    pub(super) receipt: Option<String>,
    pub(super) error: Option<String>,
    pub(super) secret_id: String,
    pub(super) duration: String,
    pub(super) duration_custom: TextEdit,
    pub(super) certificate: usize,
    pub(super) checked: bool,
    pub(super) full: bool,
    pub(super) advanced: bool,
    pub(super) use_approved: bool,
    pub(super) share_approved: bool,
    pub(super) delivery: String,
    pub(super) mode: String,
    pub(super) scope: String,
    pub(super) token: TextEdit,
    pub(super) name: TextEdit,
    pub(super) creating: bool,
    pub(super) consent_read: bool,
    pub(super) consent_end: f32,
    pub(super) consent_bottom: f32,
    /// Allow once from Home: answer as soon as the context has loaded.
    pub(super) auto: bool,
    /// What the card showed when *Allow once* was pressed: the request (see `Item::as_shown`) and
    /// the id and name of the credential it said it would use, when it named one. The answer is
    /// made only if the request as read again, and the credential chosen, are still exactly these.
    pub(super) shown: Option<(String, Option<(String, String)>)>,
}

/// One change the person makes in the review sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum ReviewEdit {
    ToggleFull,
    ToggleAdvanced,
    ToggleUse,
    ToggleShare,
    ToggleChecked,
    /// *Keep existing access and add requested use*.
    KeepExisting,
    Duration(String),
    Mode(String),
    Scope(String),
    Delivery(String),
    /// A credential from the picker, or `+` for a new one.
    PickSecret(String),
    /// A certificate from the picker, by its index.
    PickCertificate(String),
    /// Where the consent text ends and the viewport's bottom is, to know it was read.
    ConsentPosition {
        position: f32,
        viewport: bool,
    },
}

/// The sheet's text boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Token,
    Duration,
}

impl Review {
    /// Makes one change the person asked for in the sheet.
    pub(super) fn apply(&mut self, edit: ReviewEdit) {
        match edit {
            ReviewEdit::ToggleFull => self.full = !self.full,
            ReviewEdit::ToggleAdvanced => self.advanced = !self.advanced,
            ReviewEdit::ToggleUse => self.use_approved = !self.use_approved,
            ReviewEdit::ToggleShare => self.share_approved = !self.share_approved,
            ReviewEdit::ToggleChecked => self.checked = !self.checked,
            ReviewEdit::KeepExisting => {
                self.mode = "add".into();
                self.delivery = "sentinel".into();
            }
            ReviewEdit::Duration(value) => self.duration = value,
            ReviewEdit::Mode(value) => self.mode = value,
            ReviewEdit::Scope(value) => self.scope = value,
            ReviewEdit::Delivery(value) => self.delivery = value,
            ReviewEdit::PickSecret(value) => {
                self.creating = value == "+";
                if !self.creating {
                    self.secret_id = value;
                }
            }
            ReviewEdit::PickCertificate(value) => {
                if let Ok(index) = value.parse() {
                    self.certificate = index;
                    self.checked = false;
                }
            }
            ReviewEdit::ConsentPosition { position, viewport } => self.consent_position(position, viewport),
        }
    }

    /// The text box behind `field`.
    pub(super) fn field(&mut self, field: Field) -> &mut TextEdit {
        match field {
            Field::Name => &mut self.name,
            Field::Token => &mut self.token,
            Field::Duration => &mut self.duration_custom,
        }
    }

    // What the views read of the review.
    pub fn item(&self) -> &Item {
        &self.item
    }
    pub fn context(&self) -> &Value {
        &self.context
    }
    /// A key suffix for *Create credential*: the request, where the credential would go, the name
    /// typed and a keyed mark of the token typed (never the token), so a press begun on one draft
    /// can't create another (cx5:t5).
    pub fn secret_bound(&self) -> String {
        let host =
            self.item.data["hosts"].as_array().and_then(|h| h.first()).and_then(Value::as_str).unwrap_or_default();
        crate::ui::bound::suffix(&[
            &self.item.key.host,
            &self.item.key.kind,
            &self.item.key.id,
            host,
            &self.name.text,
            &crate::ui::bound::secret_part(&self.token.text),
        ])
    }

    /// A key suffix for the sheet's confirming buttons: the request, the context it was read in,
    /// and what an answer would send now, so a press begun before any of them changed lands on
    /// nothing (sec4:N2).
    pub fn bound(&self) -> String {
        let answer = match self.payload() {
            // The replacement token is followed by a keyed mark, never hashed itself (cx5:t6).
            Ok((action, mut body)) => {
                if let Some(value) = body.get("value").and_then(Value::as_str).map(crate::ui::bound::secret_part) {
                    body["value"] = Value::String(value);
                }
                format!("{action}:{body}")
            }
            Err(e) => e.message,
        };
        let fingerprint = self.context["fingerprint"].as_str().unwrap_or_default();
        crate::ui::bound::suffix(&[&self.item.key.host, &self.item.key.kind, &self.item.key.id, fingerprint, &answer])
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn resolved(&self) -> bool {
        self.resolved
    }
    pub fn receipt(&self) -> &Option<String> {
        &self.receipt
    }
    pub fn error(&self) -> &Option<String> {
        &self.error
    }
    pub fn secret_id(&self) -> &String {
        &self.secret_id
    }
    pub fn duration(&self) -> &String {
        &self.duration
    }
    pub fn duration_custom(&self) -> &TextEdit {
        &self.duration_custom
    }
    pub fn certificate(&self) -> usize {
        self.certificate
    }
    pub fn checked(&self) -> bool {
        self.checked
    }
    pub fn full(&self) -> bool {
        self.full
    }
    pub fn advanced(&self) -> bool {
        self.advanced
    }
    pub fn use_approved(&self) -> bool {
        self.use_approved
    }
    pub fn share_approved(&self) -> bool {
        self.share_approved
    }
    pub fn delivery(&self) -> &String {
        &self.delivery
    }
    pub fn mode(&self) -> &String {
        &self.mode
    }
    pub fn scope(&self) -> &String {
        &self.scope
    }
    pub fn token(&self) -> &TextEdit {
        &self.token
    }
    pub fn name(&self) -> &TextEdit {
        &self.name
    }
    pub fn creating(&self) -> bool {
        self.creating
    }
    pub fn consent_read(&self) -> bool {
        self.consent_read
    }
    pub fn consent_end(&self) -> f32 {
        self.consent_end
    }
    pub fn consent_bottom(&self) -> f32 {
        self.consent_bottom
    }

    pub(super) fn new(id: u64, generation: u64, item: Item) -> Self {
        let trust_seconds = item.data["grantTTLSeconds"].as_u64().filter(|s| *s > 0).unwrap_or(3600).to_string();
        Self {
            id,
            generation,
            loading: false,
            busy: false,
            resolved: false,
            receipt: None,
            error: None,
            context: Value::Null,
            secret_id: String::new(),
            duration: if item.kind() == "trust" { trust_seconds.clone() } else { "automatic".into() },
            duration_custom: TextEdit::new(trust_seconds),
            certificate: 0,
            checked: false,
            full: false,
            advanced: false,
            use_approved: true,
            share_approved: true,
            delivery: "sentinel".into(),
            mode: "replace".into(),
            scope: "routes".into(),
            token: TextEdit::default().secure(),
            name: TextEdit::default(),
            creating: false,
            consent_read: false,
            consent_end: f32::INFINITY,
            consent_bottom: f32::NEG_INFINITY,
            auto: false,
            shown: None,
            item,
        }
    }

    pub fn secrets(&self) -> impl Iterator<Item = &Value> {
        self.context["secrets"].as_array().into_iter().flatten()
    }

    pub fn selected_secret(&self) -> Option<&Value> {
        self.secrets().find(|secret| !self.secret_id.is_empty() && secret["id"] == self.secret_id)
    }

    /// The one credential whose routes fully cover every route the request asks for; with none
    /// or several it is `None`, and the person chooses.
    pub(super) fn matching_secret(&self) -> Option<&Value> {
        let well_known = self.item.data["wellKnownId"].as_str().filter(|s| !s.is_empty())?;
        let mut matches = self
            .secrets()
            .filter(|secret| secret["wellKnownId"] == well_known && self.item.secret_covers_routes(secret));
        let only = matches.next()?;
        matches.next().is_none().then_some(only)
    }

    pub fn certificates(&self) -> &[Value] {
        self.item.data["certificates"].as_array().map(Vec::as_slice).unwrap_or_default()
    }

    fn consent_position(&mut self, position: f32, viewport: bool) {
        if viewport {
            self.consent_bottom = position
        } else {
            self.consent_end = position
        }
        self.consent_read |= self.consent_end <= self.consent_bottom + 2.0;
    }

    pub fn approve_label(&self) -> &str {
        match self.item.kind() {
            "adoption" => "Allow leadership",
            "apiAccess" => "Enable API access",
            _ if self.item.refresh() => "Update credential",
            _ if self.item.scoped() => match (
                self.use_approved && !self.item.data["use"].is_null(),
                self.share_approved && !self.item.data["delegate"].is_null(),
            ) {
                (true, true) => "Approve use & sharing",
                (true, false) => "Approve use only",
                (false, true) => "Approve sharing",
                _ => "Approve",
            },
            _ => "Approve",
        }
    }

    pub fn payload(&self) -> Result<(&'static str, Value)> {
        let request = &self.item.data;
        if self.item.consent() {
            if !self.consent_read {
                return Err(ClientError::new("Read to the end to enable approval."));
            }
            return if self.item.refresh() {
                let token = self.token.text.trim();
                if token.is_empty() || token.len() > 65536 {
                    return Err(ClientError::new("Enter a replacement token of at most 64 KiB."));
                }
                Ok(("refresh", json!({"value":token,"via":"entered"})))
            } else {
                Ok(("approve", json!({})))
            };
        }
        let duration = if self.duration == "custom" { self.duration_custom.text.as_str() } else { &self.duration };
        if self.item.kind() == "trust" {
            if !self.checked {
                return Err(ClientError::new("Review the certificate before allowing trust."));
            }
            let cert = self
                .certificates()
                .get(self.certificate)
                .ok_or_else(|| ClientError::new("Choose a certificate to trust."))?;
            let ca = cert["isCA"] == true;
            let pin = cert[if ca { "sha256" } else { "spkiSha256" }]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ClientError::new("The selected certificate has no fingerprint."))?;
            let ttl = seconds(duration, true, None)?;
            return Ok((
                "approve",
                json!({"grantTTLSeconds":ttl,"pin":{"kind": if ca {"ca"} else {"leaf-spki"},"sha256":pin}}),
            ));
        }
        let secret = self.selected_secret();
        if !self.secret_id.is_empty() && secret.is_none() {
            return Err(ClientError::new("The selected credential is unavailable. Choose a credential again."));
        }
        if self.item.scoped() {
            let mut decision = json!({});
            let secret = secret.ok_or_else(|| ClientError::new("Choose a credential explicitly."))?;
            if (request["use"].is_null() || !self.use_approved)
                && (request["delegate"].is_null() || !self.share_approved)
            {
                return Err(ClientError::new("Choose Allow for at least one requested part."));
            }
            decision["secretId"] = secret["id"].clone();
            let ttl = seconds(duration, false, secret["maxBindingTTLSeconds"].as_u64())?;
            for (part, approve) in [("use", self.use_approved), ("delegate", self.share_approved)] {
                if request[part].is_null() {
                    continue;
                }
                decision[part] = json!({"decision": if approve { "approve" } else { "deny" }});
                if approve {
                    decision[part]["scope"] = json!(self.scope);
                    if let Some(ttl) = ttl {
                        decision[part]["ttlSeconds"] = json!(ttl);
                    }
                    if part == "use" {
                        decision[part]["as"] = json!(self.mode);
                        if self.delivery != "sentinel" {
                            if secret["allowRaw"] != true || self.mode == "add" {
                                return Err(ClientError::new(
                                    "Raw delivery requires a credential that allows it and a replacement grant.",
                                ));
                            }
                            decision[part]["raw"] = json!(self.delivery);
                        }
                    }
                }
            }
            if let Some(problem) = binding_conflict(&self.context, &decision) {
                return Err(ClientError::new(problem));
            }
            let fingerprint = self.context["fingerprint"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ClientError::new("Review the request again before applying it."))?;
            return Ok(("approve", json!({"approval":decision,"contextFingerprint":fingerprint})));
        }
        let max = secret.and_then(|s| s["maxGrantTTLSeconds"].as_u64());
        let mut decision = json!({});
        if let Some(ttl) = seconds(duration, false, max)? {
            decision["grantTTLSeconds"] = json!(ttl);
        }
        if let Some(id) = secret.and_then(|s| s["id"].as_str()).filter(|id| !id.is_empty()) {
            decision["secretId"] = json!(id);
        }
        if !request["policy"].is_null() {
            decision["policy"] = request["policy"].clone();
        }
        Ok(("approve", decision))
    }
}

pub(super) fn seconds(value: &str, trust: bool, limit: Option<u64>) -> Result<Option<u64>> {
    if value == "automatic" && !trust {
        return Ok(None);
    }
    let ttl = value
        .trim()
        .parse::<u64>()
        .map_err(|_| ClientError::new("Enter a valid duration in seconds, or choose Automatic."))?;
    if trust && !(1..=2_592_000).contains(&ttl) {
        return Err(ClientError::new("Trust must expire within 30 days."));
    }
    if let Some(limit) = limit.filter(|limit| *limit > 0)
        && (ttl == 0 || ttl > limit)
    {
        return Err(ClientError::new(format!(
            "This credential allows grants of at most {}. Choose Automatic or a shorter duration.",
            duration_label(limit)
        )));
    }
    Ok(Some(ttl))
}

pub fn duration_label(mut seconds: u64) -> String {
    let mut label = Vec::new();
    for (unit, span) in [("day", 86_400), ("hour", 3600), ("minute", 60), ("second", 1)] {
        let count = seconds / span;
        seconds %= span;
        if count > 0 {
            label.push(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
        }
    }
    label.join(", ")
}

pub fn binding_conflict(context: &Value, candidate: &Value) -> Option<&'static str> {
    let request = &context["request"];
    let secret = candidate["secretId"].as_str()?;
    let use_approved = candidate["use"]["decision"] == "approve";
    let add = candidate["use"]["as"] == "add";
    let share = candidate["delegate"]["decision"] == "approve";
    for holder in context["held"].as_array().into_iter().flatten() {
        if holder["envVar"] == request["envName"]
            && holder["use"] == true
            && holder["adds"] != true
            && string(holder, "notApplied", "").is_empty()
            && holder["secretId"] != secret
            && (holder["from"] == "sandbox" && holder["fromId"] == request["sandboxId"] || use_approved && add)
        {
            return Some(
                "This variable already holds another credential. An addition must use that credential; a box-level binding pins the choice.",
            );
        }
    }
    for binding in context["bindings"].as_array().into_iter().flatten() {
        if binding["secretId"] == secret
            && binding["targetId"] == request["sandboxId"]
            && !string(binding, "parentId", "").is_empty()
        {
            if share && binding["delegate"] == true {
                return Some(
                    "This task’s existing delegation came from another task. Denying sharing leaves it unchanged.",
                );
            }
            if use_approved && !add && binding["use"] == true && binding["envVar"] == request["envName"] {
                return Some(
                    "This task’s existing access was delegated by another task. This approval cannot replace that grant.",
                );
            }
        }
    }
    None
}
