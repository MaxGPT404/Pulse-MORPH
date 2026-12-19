//! Минимальный host-прототип Permission Broker.
//! Это не граница безопасности ОС: все вызовы пока находятся в одном процессе.

use serde_json::Value;
use std::collections::BTreeMap;

const MAX_GRANTS: usize = 1024;
const MAX_PENDING_APPROVALS: usize = 128;
const MAX_ARGUMENT_NODES: usize = 1024;
const MAX_ARGUMENT_DEPTH: usize = 16;
const MAX_ARGUMENT_TEXT_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiskLevel {
    R0,
    R1,
    R2,
    R3,
}

impl RiskLevel {
    fn requires_one_time_approval(self) -> bool {
        matches!(self, Self::R2 | Self::R3)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolPolicy {
    pub tool_id: String,
    pub version: u32,
    pub allowed_actions: Vec<String>,
    pub risk: RiskLevel,
    pub enabled: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolCall {
    pub subject: String,
    pub tool_id: String,
    pub tool_version: u32,
    pub action: String,
    /// Точный идентификатор ресурса. Шаблоны и wildcard пока запрещены.
    pub resource_id: String,
    /// Сравнивается целиком, включая все вложенные значения.
    pub arguments: Value,
    /// Для R3 вызывающая доверенная системная служба должна предоставить
    /// идентификатор проверенной точки восстановления.
    pub recovery_checkpoint: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PermissionGrant {
    pub subject: String,
    pub tool_id: String,
    pub action: String,
    pub resource_id: String,
    pub expires_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct GrantId(u64);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ApprovalTicket(u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorizationError {
    InvalidPolicy,
    DuplicateTool,
    DuplicateAction,
    TooManyGrants,
    TooManyPendingApprovals,
    ArgumentsTooLarge,
    UnknownTool,
    ToolDisabled,
    UnsupportedToolVersion,
    ActionNotAllowed,
    InvalidGrant,
    GrantIdExhausted,
    ApprovalIdExhausted,
    ApprovalRequired,
    ApprovalNotFound,
    ApprovalMismatch,
    UnexpectedApproval,
    RecoveryCheckpointRequired,
}

#[derive(Default)]
pub struct PermissionBroker {
    policies: BTreeMap<String, ToolPolicy>,
    grants: BTreeMap<GrantId, PermissionGrant>,
    pending_approvals: BTreeMap<ApprovalTicket, ToolCall>,
    next_grant_id: u64,
    next_approval_id: u64,
}

impl PermissionBroker {
    /// Политики загружаются доверенным системным кодом, не моделью и не Skill.
    pub fn new(policies: Vec<ToolPolicy>) -> Result<Self, AuthorizationError> {
        let mut broker = Self::default();
        for policy in policies {
            if policy.tool_id.trim().is_empty()
                || policy.tool_id.len() > 128
                || policy.tool_id.trim() != policy.tool_id
                || policy.version == 0
                || policy.allowed_actions.is_empty()
                || policy.allowed_actions.len() > 64
                || policy.allowed_actions.iter().any(|action| {
                    action.trim().is_empty() || action.len() > 128 || action.trim() != action
                })
            {
                return Err(AuthorizationError::InvalidPolicy);
            }
            let mut unique_actions = std::collections::BTreeMap::new();
            for action in &policy.allowed_actions {
                if unique_actions.insert(action, ()).is_some() {
                    return Err(AuthorizationError::DuplicateAction);
                }
            }
            if broker.policies.contains_key(&policy.tool_id) {
                return Err(AuthorizationError::DuplicateTool);
            }
            broker.policies.insert(policy.tool_id.clone(), policy);
        }
        Ok(broker)
    }

    pub fn add_grant(
        &mut self,
        grant: PermissionGrant,
    ) -> Result<GrantId, AuthorizationError> {
        let policy = self.policy_for(&grant.tool_id)?;
        if self.grants.len() >= MAX_GRANTS {
            return Err(AuthorizationError::TooManyGrants);
        }
        if policy.risk.requires_one_time_approval()
            || grant.subject.trim().is_empty()
            || grant.subject.len() > 128
            || grant.subject.trim() != grant.subject
            || grant.action.trim().is_empty()
            || grant.resource_id.trim().is_empty()
            || grant.resource_id.len() > 1024
            || grant.resource_id.trim() != grant.resource_id
            || !policy.allowed_actions.contains(&grant.action)
        {
            return Err(AuthorizationError::InvalidGrant);
        }

        let id = GrantId(self.next_grant_id);
        self.next_grant_id = self.next_grant_id
            .checked_add(1)
            .ok_or(AuthorizationError::GrantIdExhausted)?;
        self.grants.insert(id, grant);
        Ok(id)
    }

    pub fn revoke_grant(&mut self, id: GrantId) -> bool {
        self.grants.remove(&id).is_some()
    }

    /// Вызывается только обработчиком явного подтверждения в доверенном UI.
    /// Сам факт создания заявки или текст внутри документа подтверждением не является.
    pub fn issue_approval(
        &mut self,
        call: ToolCall,
    ) -> Result<ApprovalTicket, AuthorizationError> {
        let policy = self.policy_for(&call.tool_id)?;
        self.validate_call(policy, &call)?;
        if !policy.risk.requires_one_time_approval() {
            return Err(AuthorizationError::UnexpectedApproval);
        }
        if self.pending_approvals.len() >= MAX_PENDING_APPROVALS {
            return Err(AuthorizationError::TooManyPendingApprovals);
        }
        if policy.risk == RiskLevel::R3
            && call.recovery_checkpoint.as_deref().is_none_or(str::is_empty)
        {
            return Err(AuthorizationError::RecoveryCheckpointRequired);
        }

        let ticket = ApprovalTicket(self.next_approval_id);
        self.next_approval_id = self.next_approval_id
            .checked_add(1)
            .ok_or(AuthorizationError::ApprovalIdExhausted)?;
        self.pending_approvals.insert(ticket, call);
        Ok(ticket)
    }

    /// Проверка выполняется непосредственно перед вызовом инструмента.
    /// Одноразовый ticket удаляется даже при несовпадении аргументов.
    pub fn authorize(
        &mut self,
        call: &ToolCall,
        now_ms: u64,
        approval: Option<ApprovalTicket>,
    ) -> Result<(), AuthorizationError> {
        if let Some(ticket) = approval {
            // Consume the ticket before validating the attempted call. Even a
            // malformed or otherwise invalid mutation must not preserve approval.
            let approved_call = self.pending_approvals
                .remove(&ticket)
                .ok_or(AuthorizationError::ApprovalNotFound)?;
            if approved_call != *call {
                return Err(AuthorizationError::ApprovalMismatch);
            }

            let policy = self.policy_for(&call.tool_id)?;
            self.validate_call(policy, call)?;
            if !policy.risk.requires_one_time_approval() {
                return Err(AuthorizationError::UnexpectedApproval);
            }
            return Ok(());
        }

        let policy = self.policy_for(&call.tool_id)?;
        self.validate_call(policy, call)?;
        if policy.risk.requires_one_time_approval() {
            return Err(AuthorizationError::ApprovalRequired);
        }

        let granted = self.grants.values().any(|grant| {
            grant.subject == call.subject
                && grant.tool_id == call.tool_id
                && grant.action == call.action
                && grant.resource_id == call.resource_id
                && grant.expires_at_ms.is_none_or(|expires| now_ms < expires)
        });
        if granted {
            Ok(())
        } else {
            Err(AuthorizationError::InvalidGrant)
        }
    }

    fn policy_for(&self, tool_id: &str) -> Result<&ToolPolicy, AuthorizationError> {
        let policy = self.policies.get(tool_id).ok_or(AuthorizationError::UnknownTool)?;
        if !policy.enabled {
            return Err(AuthorizationError::ToolDisabled);
        }
        Ok(policy)
    }

    fn validate_call(
        &self,
        policy: &ToolPolicy,
        call: &ToolCall,
    ) -> Result<(), AuthorizationError> {
        if call.subject.trim().is_empty()
            || call.subject.len() > 128
            || call.subject.trim() != call.subject
            || call.resource_id.trim().is_empty()
            || call.resource_id.len() > 1024
            || call.resource_id.trim() != call.resource_id
            || call.recovery_checkpoint.as_ref().is_some_and(|id| {
                id.trim().is_empty() || id.len() > 256 || id.trim() != id
            })
        {
            return Err(AuthorizationError::InvalidGrant);
        }
        if !arguments_within_limits(&call.arguments) {
            return Err(AuthorizationError::ArgumentsTooLarge);
        }
        if call.tool_version != policy.version {
            return Err(AuthorizationError::UnsupportedToolVersion);
        }
        if !policy.allowed_actions.contains(&call.action) {
            return Err(AuthorizationError::ActionNotAllowed);
        }
        Ok(())
    }
}

fn arguments_within_limits(value: &Value) -> bool {
    fn visit(value: &Value, depth: usize, nodes: &mut usize, text_bytes: &mut usize) -> bool {
        if depth > MAX_ARGUMENT_DEPTH {
            return false;
        }
        *nodes += 1;
        if *nodes > MAX_ARGUMENT_NODES {
            return false;
        }
        match value {
            Value::String(value) => {
                *text_bytes += value.len();
                *text_bytes <= MAX_ARGUMENT_TEXT_BYTES
            }
            Value::Array(values) => values.iter().all(|value| {
                visit(value, depth + 1, nodes, text_bytes)
            }),
            Value::Object(values) => values.iter().all(|(key, value)| {
                *text_bytes += key.len();
                *text_bytes <= MAX_ARGUMENT_TEXT_BYTES
                    && visit(value, depth + 1, nodes, text_bytes)
            }),
            _ => true,
        }
    }

    let mut nodes = 0;
    let mut text_bytes = 0;
    visit(value, 0, &mut nodes, &mut text_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn broker() -> PermissionBroker {
        PermissionBroker::new(vec![
            ToolPolicy {
                tool_id: "notes".into(),
                version: 1,
                allowed_actions: vec!["read".into(), "write".into(), "delete".into()],
                risk: RiskLevel::R1,
                enabled: true,
            },
            ToolPolicy {
                tool_id: "system.settings".into(),
                version: 2,
                allowed_actions: vec!["change_network".into()],
                risk: RiskLevel::R2,
                enabled: true,
            },
            ToolPolicy {
                tool_id: "system.storage".into(),
                version: 1,
                allowed_actions: vec!["delete_data".into()],
                risk: RiskLevel::R3,
                enabled: true,
            },
        ]).unwrap()
    }

    fn call(tool: &str, action: &str, resource: &str) -> ToolCall {
        ToolCall {
            subject: "skill.notes".into(),
            tool_id: tool.into(),
            tool_version: if tool == "system.settings" { 2 } else { 1 },
            action: action.into(),
            resource_id: resource.into(),
            arguments: serde_json::json!({"path": resource, "value": "draft"}),
            recovery_checkpoint: None,
        }
    }

    #[test]
    fn policies_reject_duplicate_actions_and_malformed_identifiers() {
        let duplicate = ToolPolicy {
            tool_id: "notes".into(),
            version: 1,
            allowed_actions: vec!["read".into(), "read".into()],
            risk: RiskLevel::R1,
            enabled: true,
        };
        assert!(matches!(
            PermissionBroker::new(vec![duplicate]),
            Err(AuthorizationError::DuplicateAction)
        ));

        let malformed = ToolPolicy {
            tool_id: " notes".into(),
            version: 1,
            allowed_actions: vec!["read".into()],
            risk: RiskLevel::R1,
            enabled: true,
        };
        assert!(matches!(
            PermissionBroker::new(vec![malformed]),
            Err(AuthorizationError::InvalidPolicy)
        ));
    }

    #[test]
    fn oversized_or_padded_resource_identifiers_are_rejected() {
        let mut broker = broker();
        let invalid = PermissionGrant {
            subject: "skill.notes".into(),
            tool_id: "notes".into(),
            action: "read".into(),
            resource_id: format!(" {}", "x".repeat(1024)),
            expires_at_ms: None,
        };
        assert_eq!(broker.add_grant(invalid), Err(AuthorizationError::InvalidGrant));
    }

    #[test]
    fn pending_approval_queue_has_a_hard_limit() {
        let mut broker = broker();
        let request = call("system.settings", "change_network", "network/profile-1");
        for _ in 0..MAX_PENDING_APPROVALS {
            broker.issue_approval(request.clone()).unwrap();
        }
        assert_eq!(
            broker.issue_approval(request),
            Err(AuthorizationError::TooManyPendingApprovals)
        );
    }

    #[test]
    fn deeply_nested_arguments_are_rejected() {
        let mut broker = broker();
        let mut request = call("notes", "read", "/notes/a");
        let mut nested = Value::Null;
        for _ in 0..(MAX_ARGUMENT_DEPTH + 1) {
            nested = Value::Array(vec![nested]);
        }
        request.arguments = nested;
        assert_eq!(
            broker.authorize(&request, 0, None),
            Err(AuthorizationError::ArgumentsTooLarge)
        );
    }

    #[test]
    fn oversized_argument_payloads_are_rejected() {
        let mut broker = broker();
        let mut request = call("notes", "read", "/notes/a");
        request.arguments = serde_json::json!({"payload": "x".repeat(MAX_ARGUMENT_TEXT_BYTES + 1)});
        assert_eq!(
            broker.authorize(&request, 0, None),
            Err(AuthorizationError::ArgumentsTooLarge)
        );
    }

    #[test]
    fn deny_by_default_and_unknown_tools_are_rejected() {
        let mut broker = broker();
        let request = call("notes", "read", "/notes/a");
        assert_eq!(
            broker.authorize(&request, 0, None),
            Err(AuthorizationError::InvalidGrant)
        );
        let unknown = call("shell", "execute", "/");
        assert_eq!(
            broker.authorize(&unknown, 0, None),
            Err(AuthorizationError::UnknownTool)
        );
    }

    #[test]
    fn read_grant_does_not_authorize_write_or_another_resource() {
        let mut broker = broker();
        broker.add_grant(PermissionGrant {
            subject: "skill.notes".into(),
            tool_id: "notes".into(),
            action: "read".into(),
            resource_id: "/notes/a".into(),
            expires_at_ms: None,
        }).unwrap();

        let read = call("notes", "read", "/notes/a");
        assert_eq!(broker.authorize(&read, 10, None), Ok(()));

        let write = call("notes", "write", "/notes/a");
        assert_eq!(broker.authorize(&write, 10, None), Err(AuthorizationError::InvalidGrant));

        let other_file = call("notes", "read", "/notes/b");
        assert_eq!(broker.authorize(&other_file, 10, None), Err(AuthorizationError::InvalidGrant));
    }

    #[test]
    fn expired_and_revoked_grants_are_denied() {
        let mut broker = broker();
        let id = broker.add_grant(PermissionGrant {
            subject: "skill.notes".into(),
            tool_id: "notes".into(),
            action: "read".into(),
            resource_id: "/notes/a".into(),
            expires_at_ms: Some(50),
        }).unwrap();
        let request = call("notes", "read", "/notes/a");
        assert_eq!(broker.authorize(&request, 50, None), Err(AuthorizationError::InvalidGrant));
        assert!(broker.revoke_grant(id));
        assert_eq!(broker.authorize(&request, 10, None), Err(AuthorizationError::InvalidGrant));
    }

    #[test]
    fn high_risk_action_requires_exact_one_time_approval() {
        let mut broker = broker();
        let request = call("system.settings", "change_network", "network/profile-1");
        assert_eq!(
            broker.authorize(&request, 0, None),
            Err(AuthorizationError::ApprovalRequired)
        );
        let ticket = broker.issue_approval(request.clone()).unwrap();
        assert_eq!(broker.authorize(&request, 0, Some(ticket)), Ok(()));
        assert_eq!(
            broker.authorize(&request, 0, Some(ticket)),
            Err(AuthorizationError::ApprovalNotFound)
        );
    }

    #[test]
    fn changing_arguments_invalidates_and_consumes_approval() {
        let mut broker = broker();
        let approved = call("system.settings", "change_network", "network/profile-1");
        let ticket = broker.issue_approval(approved.clone()).unwrap();
        let mut changed = approved;
        changed.arguments["value"] = serde_json::json!("attacker-controlled");
        assert_eq!(
            broker.authorize(&changed, 0, Some(ticket)),
            Err(AuthorizationError::ApprovalMismatch)
        );
        assert_eq!(
            broker.authorize(&changed, 0, Some(ticket)),
            Err(AuthorizationError::ApprovalNotFound)
        );
    }

    #[test]
    fn approval_is_consumed_when_mutated_call_fails_policy_validation() {
        let mut broker = broker();
        let approved = call("system.settings", "change_network", "network/profile-1");
        let ticket = broker.issue_approval(approved.clone()).unwrap();
        let mut changed = approved.clone();
        changed.tool_version = 999;

        assert_eq!(
            broker.authorize(&changed, 0, Some(ticket)),
            Err(AuthorizationError::ApprovalMismatch)
        );
        assert_eq!(
            broker.authorize(&approved, 0, Some(ticket)),
            Err(AuthorizationError::ApprovalNotFound)
        );
    }

    #[test]
    fn r3_requires_a_recovery_checkpoint_before_approval() {
        let mut broker = broker();
        let mut request = call("system.storage", "delete_data", "storage/user-data");
        assert_eq!(
            broker.issue_approval(request.clone()),
            Err(AuthorizationError::RecoveryCheckpointRequired)
        );
        request.recovery_checkpoint = Some("snapshot-2026-12-19-001".into());
        let ticket = broker.issue_approval(request.clone()).unwrap();
        assert_eq!(broker.authorize(&request, 0, Some(ticket)), Ok(()));
    }

    #[test]
    fn disabled_tools_and_wrong_versions_are_rejected() {
        let mut broker = PermissionBroker::new(vec![
            ToolPolicy {
                tool_id: "disabled".into(),
                version: 1,
                allowed_actions: vec!["read".into()],
                risk: RiskLevel::R0,
                enabled: false,
            },
            ToolPolicy {
                tool_id: "versioned".into(),
                version: 2,
                allowed_actions: vec!["read".into()],
                risk: RiskLevel::R0,
                enabled: true,
            },
        ]).unwrap();
        let disabled = ToolCall {
            subject: "test".into(), tool_id: "disabled".into(), tool_version: 1,
            action: "read".into(), resource_id: "/x".into(),
            arguments: Value::Null, recovery_checkpoint: None,
        };
        assert_eq!(broker.authorize(&disabled, 0, None), Err(AuthorizationError::ToolDisabled));

        let wrong_version = ToolCall { tool_id: "versioned".into(), ..disabled };
        assert_eq!(broker.authorize(&wrong_version, 0, None), Err(AuthorizationError::UnsupportedToolVersion));
    }
}
