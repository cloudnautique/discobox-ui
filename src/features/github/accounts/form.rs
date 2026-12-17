//! The GitHub setup's drafts: what is typed into the setup card and the token form. Settings ▸
//! Credentials and a review on the Needs you page each keep one, beside their own `Accounts`.

use rune::TextEdit;

pub struct Form {
    /// The name the GitHub app is made with: asked for in the setup card.
    pub app_name: TextEdit,
    pub app_owner: TextEdit,
    /// "Use an existing GitHub App": its page address and client ID.
    pub existing_url: TextEdit,
    pub existing_id: TextEdit,
    /// Owner: an organisation (its login below) instead of the person's own account.
    pub existing_org: bool,
    pub existing_owner: TextEdit,
    /// "Let other accounts install it": off unless ticked.
    pub app_public: bool,
    /// "Let it create repositories and forks": off unless ticked.
    pub app_admin: bool,
    pub token: TextEdit,
    pub scope: TextEdit,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            app_name: TextEdit::new(crate::features::github::app::suggested_name()),
            app_owner: TextEdit::new(""),
            existing_url: TextEdit::new(""),
            existing_id: TextEdit::new(""),
            existing_org: false,
            existing_owner: TextEdit::new(""),
            app_public: false,
            app_admin: false,
            token: TextEdit::new(""),
            scope: TextEdit::new(""),
        }
    }
}

/// A token typed into the form is wiped from memory with it.
impl Drop for Form {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.token.text.zeroize();
    }
}
