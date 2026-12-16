//! Running an action a script dispatched against the state.

use super::*;
use crate::app::State;
pub use model::{Action, BoxesAction, ShellAction};
use rune::Tx;

/// Runs one action from a script against `State`.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::RefreshServices {}
        | Action::ReconnectPorts {}
        | Action::OpenDesktop {}
        | Action::OpenPort { .. }
        | Action::PortMenu { .. }
        | Action::CopyAddress { .. } => inspector::apply(s, action, tx),
        Action::RailPort { .. }
        | Action::RailServices {}
        | Action::Shell { action: ShellAction::ToggleInspector {} } => rail::apply(s, action, tx),
        Action::TaskServices { pane, action } => {
            if s.task_services_key().as_deref() == Some(pane.as_str()) {
                inspector::apply_services(s, crate::features::services::Slot::Task, *action, tx);
            }
        }
        Action::Work { action } => work::apply(s, action),
        Action::Tasks { action } => tasks::apply(s, action, tx),
        Action::SelectBox { .. }
        | Action::Boxes { action: BoxesAction::Confirm { .. } }
        | Action::Boxes { action: BoxesAction::ToggleArchived {} }
        | Action::Boxes { action: BoxesAction::PickArchived { .. } }
        | Action::Boxes { action: BoxesAction::PickAllArchived {} }
        | Action::Boxes { action: BoxesAction::PurgePicked {} }
        | Action::Boxes { action: BoxesAction::FilterMenu {} }
        | Action::Boxes { action: BoxesAction::RemoveFilter { .. } }
        | Action::Boxes { action: BoxesAction::ClearFilters {} }
        | Action::Boxes { action: BoxesAction::ShowAllComputers {} }
        | Action::Boxes { action: BoxesAction::ToggleGroup { .. } } => boxes::apply(s, action, tx),
        Action::Boxes { action: action @ (BoxesAction::SelectAll {} | BoxesAction::BulkMenu {}) } => {
            bulk::apply(s, action, tx)
        }
        Action::Shell { action: ShellAction::WorkerTab { .. } } | Action::ShowEarlierSteps {} => {
            activity::apply(s, action)
        }
        Action::Shell { action: ShellAction::ManagerTab { .. } }
        | Action::ManagerReport { .. }
        | Action::ManagerReportInFiles {}
        | Action::OpenWorker { .. } => managers::apply(s, action),
        Action::Approvals { action } => s.act_approvals(action),
        Action::Shell { action: ShellAction::OpenPanel { .. } }
        | Action::Shell { action: ShellAction::TogglePanel {} }
        | Action::Shell { action: ShellAction::DockPanel { .. } } => panel::apply(s, action),
        Action::Shell { action: ShellAction::PanelBoxMenu {} } => {
            if let Some(tx) = tx {
                panel::box_menu(s, tx);
            }
        }
        Action::Boxes { action: BoxesAction::Start { .. } }
        | Action::ToggleFiles {}
        | Action::ToggleDetails {}
        | Action::OpenDesktopWindow {}
        | Action::OpenEditor { .. }
        | Action::EditorMenu { .. }
        | Action::ToolsMenu { .. }
        | Action::BoxMenu { .. } => workspace::apply(s, action, tx),
        // The Settings window's (`settings::apply`).
        Action::SetSettingsTab { .. }
        | Action::CatalogComputerMenu {}
        | Action::MakeDefaultHarness { .. }
        | Action::ManageHarness { .. }
        | Action::OpenCredential { .. }
        | Action::RefreshCatalog {}
        | Action::KindMenu {}
        | Action::ToggleEnrollment {}
        | Action::ToggleAdvanced {}
        | Action::SetDirectOnly { .. }
        | Action::ShowPeerId {}
        | Action::CopyPeerId {}
        | Action::CopyDiagnostics {}
        | Action::RevealDiagnosticsLog {}
        | Action::CopyEnrollment {}
        | Action::EditCredentialRoutes {}
        | Action::ToggleCredentialExpiry {}
        | Action::ToggleHarnessSection { .. }
        | Action::ToggleHarnessManagerDefault {}
        | Action::MakeHarnessDefault {}
        | Action::HarnessSourceMenu {}
        | Action::OpenHarnessSource {}
        | Action::ReviewHarness {}
        | Action::NewBoxForHarness {}
        | Action::ToggleHarnessReviewed {}
        | Action::SetTheme { .. }
        | Action::SetPref { .. }
        | Action::CompactRailMenu {}
        | Action::TestNotification {}
        | Action::RestoreNormalRefresh {}
        | Action::SaveKeybindings {}
        | Action::RestoreKeybindings {}
        | Action::LeaderMenu {}
        | Action::SelectConnection { .. }
        | Action::AddConnection {}
        | Action::EditConnection {}
        | Action::RemoveConnection {}
        | Action::ConnectComputer { .. }
        | Action::DisconnectComputer { .. }
        | Action::IdentityConnect { .. }
        | Action::IdentityOpenDevice {}
        | Action::IdentityApprove {}
        | Action::IdentityCancel {}
        | Action::IdentityAddToken {}
        | Action::IdentitySaveToken {}
        | Action::IdentityBreak {}
        | Action::IdentityAppStep {}
        | Action::IdentityAddApp {}
        | Action::IdentityUseExisting {}
        | Action::IdentityAddExisting {}
        | Action::IdentityToggleExistingOrg {}
        | Action::IdentityCloseCard {}
        | Action::IdentityTogglePublic {}
        | Action::IdentityToggleAdmin {}
        | Action::IdentityContinueApp { .. }
        | Action::IdentityRemoveApp { .. }
        | Action::IdentitySetUpAgain { .. }
        | Action::IdentityCheckAgain { .. }
        | Action::IdentityConnectWith { .. }
        | Action::IdentityAppReset {}
        | Action::IdentityOpenSettings {}
        | Action::IdentityOpenInstall {}
        | Action::IdentityReconnect { .. }
        | Action::IdentityRemove { .. } => {}
        Action::Shell { action: ShellAction::Home {} }
        | Action::Shell { action: ShellAction::Work {} }
        | Action::Shell { action: ShellAction::NewManager {} }
        | Action::Shell { action: ShellAction::Review { .. } }
        | Action::Shell { action: ShellAction::Menu {} }
        | Action::ToggleSidebar { .. }
        | Action::OpenPoolResources { .. }
        | Action::Shell { action: ShellAction::ComputerMenu {} }
        | Action::Shell { action: ShellAction::Setup { .. } } => shell::apply(s, action, tx),
        Action::Shell {
            action:
                action @ (ShellAction::ToggleSidebar {}
                | ShellAction::Refresh {}
                | ShellAction::ToggleShells { .. }
                | ShellAction::NewShell { .. }
                | ShellAction::ReloadTerminals {}
                | ShellAction::Reconnect { .. }),
        } => statusbar::apply(s, action),
        Action::HomeReview { .. }
        | Action::HomeFeedMore {}
        | Action::HomeComputersMore {}
        | Action::HomeRecognise { .. }
        | Action::HomeRecogniseToggle { .. } => home::apply(s, action),
        Action::OnboardingCancel {} | Action::Onboarding { .. } | Action::Github { .. } => onboarding::apply(s, action),
        Action::Shell { action: ShellAction::HarnessesTab { .. } }
        | Action::HarnessMakeDefault { .. }
        | Action::Harness { .. }
        | Action::HarnessManage {}
        | Action::HarnessSettings { .. } => harnesses::apply(s, action),
        Action::RunCommand { .. } => commands::apply(s, action, tx),
        Action::ClosePool {}
        | Action::RefreshPool {}
        | Action::PoolMenu {}
        | Action::PoolSortMenu {}
        | Action::PoolNetwork {}
        | Action::TogglePoolBox { .. }
        | Action::ReviewPoolStop {}
        | Action::ReviewPoolClear {}
        | Action::CommitPool {} => pool::apply(s, action, tx),
        Action::CloseNewBox {}
        | Action::NewBoxMenu { .. }
        | Action::ToggleNewBoxSecrets {}
        | Action::AddNewBoxSecret {}
        | Action::RemoveNewBoxSecret { .. }
        | Action::ToggleNewBoxResources {}
        | Action::ManageNewBoxResources {} => new_box::apply(s, action, tx),
    }
}
