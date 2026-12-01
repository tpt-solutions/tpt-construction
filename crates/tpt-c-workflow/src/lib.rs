// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Approval workflows and state machines for construction field processes.
//!
//! Construction administration is governed by a small set of recurring
//! approval cycles: Requests for Information (RFI), Submittals, Punch List
//! items, Issues, Change Orders, Notices, and Transmittals. Each follows a
//! predictable lifecycle, so rather than hand-rolling ad-hoc status flags this
//! crate provides a reusable [`StateMachine`] plus typed wrappers around the
//! seven canonical workflows.
//!
//! A [`Workflow`] ties a [`StateMachine`] to the routing metadata that makes an
//! approval meaningful: who is assigned to each step, when it is due, and an
//! append-only transition history carrying `AuditMeta` records.

mod routing;
mod state_machine;
mod workflows;

pub use routing::{Assignment, DueDate, Escalation, Role, RoutingError};
pub use state_machine::{StateMachine, StateName, TransitionError};
pub use workflows::{
    ChangeOrderState, ChangeOrderWorkflow, IssueState, IssueWorkflow, NoticeState, NoticeWorkflow,
    PunchListState, PunchListWorkflow, RfiState, RfiWorkflow, SubmittalState, SubmittalWorkflow,
    TransmittalState, TransmittalWorkflow, WorkflowError, WorkflowInstance, WorkflowKind,
};

/// Alias for the generic workflow instance type.
pub type Workflow<S> = WorkflowInstance<S>;

/// Open a field [`IssueWorkflow`] for a mesh clash between two items.
///
/// The issue identifier is `clash:<a>:<b>`, so the same pair always maps to the same
/// issue. Callers pass the two items in the order the clash detector reports them.
/// The issue then follows the usual lifecycle: open, assigned, in progress,
/// resolved, closed.
pub fn clash_issue<I: std::fmt::Display>(a: &I, b: &I) -> IssueWorkflow {
    IssueWorkflow::new(format!("clash:{a}:{b}"))
}

/// Build a fresh [`RfiWorkflow`] for a new request.
///
/// Generates a UUID-backed RFI identifier internally so callers
/// never deal with identifier plumbing.
pub fn new_rfi() -> RfiWorkflow {
    workflows::RfiWorkflow::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::{AuditMeta, ElementId};
    use uuid::Uuid;

    fn meta() -> AuditMeta {
        AuditMeta::new("alice", "2026-01-01T00:00:00Z")
    }

    #[test]
    fn a_clash_issue_is_identified_by_its_pair_and_follows_the_issue_lifecycle() {
        let a = ElementId::from_uuid(Uuid::from_u128(1));
        let b = ElementId::from_uuid(Uuid::from_u128(2));
        let mut issue = clash_issue(&a, &b);
        assert_eq!(issue.id, format!("clash:{a}:{b}"));
        assert_eq!(issue.state(), workflows::IssueState::Open);
        // A clash cannot be started before it is assigned.
        assert!(issue.start(meta()).is_err());
        issue.assign("site engineer", meta()).unwrap();
        issue.start(meta()).unwrap();
        issue.resolve(meta()).unwrap();
        issue.close(meta()).unwrap();
        assert_eq!(issue.state(), workflows::IssueState::Closed);
    }
}
