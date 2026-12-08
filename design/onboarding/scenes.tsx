// Entry for the onboarding wireframes (docs/design/onboarding/README.md). Each export is one
// scene, listed in scenes.json and rendered by `cargo test design_onboarding -- --ignored`.
export { firstRun } from "./first_run";
export { setupRepo, setupJob, setupCredentials, setupReview } from "./setup";
export { credentialAdd, credentialsExplainer, approvalMoment, credentialsPage } from "./credentials";
export { assessmentRunning, assessmentReport, noRepoManager, taskView } from "./manager";
