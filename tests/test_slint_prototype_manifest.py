"""Структурные проверки host-прототипа Slint."""

import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "ui" / "slint"


class SlintPrototypeManifestTests(unittest.TestCase):
    def test_slint_and_slint_build_versions_are_pinned_together(self):
        manifest = (PROJECT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn('slint = "=1.19.1"', manifest)
        self.assertIn('slint-build = "=1.19.1"', manifest)

    def test_build_script_compiles_the_declared_ui_file(self):
        build_script = (PROJECT / "build.rs").read_text(encoding="utf-8")
        self.assertIn('slint_build::compile("ui/main.slint")', build_script)

    def test_ui_emits_semantic_action_instead_of_hardcoded_mode_switch(self):
        ui = (PROJECT / "ui" / "main.slint").read_text(encoding="utf-8")
        self.assertIn("callback input_source_requested(string)", ui)
        self.assertIn('root.input_source_requested("BTN_MENU")', ui)
        self.assertIn('mode_label: "CONSOLE / GAME"', ui)
        self.assertIn("TouchArea", ui)

    def test_rust_loads_the_shared_json_input_profile(self):
        manifest = (PROJECT / "Cargo.toml").read_text(encoding="utf-8")
        source = (PROJECT / "src" / "main.rs").read_text(encoding="utf-8")
        loader = (PROJECT / "src" / "input_mapping.rs").read_text(encoding="utf-8")
        self.assertIn('serde_json = "1"', manifest)
        self.assertIn("InputMappingProfile::from_json", source)
        self.assertIn("morph-generic-example.json", source + loader)
        self.assertIn("Unsupported input mapping schema version", loader)

    def test_rust_routes_semantic_action_and_runs_window(self):
        source = (PROJECT / "src" / "main.rs").read_text(encoding="utf-8")
        mode = (PROJECT / "src" / "mode.rs").read_text(encoding="utf-8")
        self.assertIn("on_input_source_requested", source)
        self.assertIn("NormalizedInputEvent::Button", source)
        self.assertIn("map_event", source)
        self.assertIn("dispatch_action", source)
        self.assertIn("route_semantic_event", source)
        self.assertIn("ActionRoutingContext", source)
        self.assertIn('"system.switch_mode"', mode)
        self.assertIn('"Unknown semantic action"', mode)
        self.assertIn("window.run()", source)
        self.assertIn("foreground_application: None", source)
        self.assertIn("mod app_session;", source)

    def test_rust_action_router_has_mode_and_foreground_gates(self):
        router = (PROJECT / "src" / "action_router.rs").read_text(encoding="utf-8")
        self.assertIn("ActionTarget::System", router)
        self.assertIn("ActionTarget::Shell", router)
        self.assertIn("ActionTarget::ForegroundApplication", router)
        self.assertIn("RoutingError::WrongMode", router)
        self.assertIn("RoutingError::NoForegroundApplication", router)
        self.assertIn("dispatch_routed_event", router)
        self.assertIn("ApplicationSession", router)
        self.assertIn("ApplicationSessionState::Running", router)
        self.assertIn("is_foreground_running_in", router)
        self.assertIn("full_input_profile_to_foreground_session_path_is_enforced", router)
        self.assertIn("computer_pointer_event_requires_running_computer_compatible_session", router)

    def test_rust_application_session_model_exists(self):
        sessions = (PROJECT / "src" / "app_session.rs").read_text(encoding="utf-8")
        self.assertIn("ApplicationSessionState", sessions)
        self.assertIn("pub fn launch", sessions)
        self.assertIn("pub fn pause", sessions)
        self.assertIn("pub fn resume", sessions)
        self.assertIn("pub fn stop", sessions)


    def test_input_adapter_resets_active_controls_before_disconnect(self):
        adapter = (PROJECT / "src" / "input_adapter.rs").read_text(encoding="utf-8")
        self.assertIn("active_inputs", adapter)
        self.assertIn("disconnect_synthesizes_release_and_zero_events_before_device_removal", adapter)
        self.assertIn("last_issued_device_id", adapter)
        self.assertIn("DeviceIdAlreadyUsed", adapter)
        self.assertIn("Monotonically increasing identifier for one connection session", adapter)
        self.assertIn("reconnect_requires_a_new_device_id_for_the_new_session", adapter)
        self.assertIn("InputValue::Button { input_id, pressed: false }", adapter)
        self.assertIn("InputValue::Axis { axis_id, value: 0.0 }", adapter)
        self.assertIn("InputValue::Trigger { trigger_id, value: 0.0 }", adapter)
        self.assertIn("DeviceDisconnected { device_id }", adapter)

    def test_readme_does_not_claim_hardware_validation(self):
        readme = (PROJECT / "README.md").read_text(encoding="utf-8")
        self.assertIn("не проверяет", readme)
        self.assertIn("RK3588S2", readme)


    def test_input_event_processor_rejects_duplicate_backend_failure_and_late_lifecycle_events(self):
        processor = (PROJECT / "src" / "input_event_processor.rs").read_text(encoding="utf-8")
        self.assertIn("if !self.backend_available", processor)
        self.assertIn("BackendUnavailable", processor)
        self.assertIn("backend_reset_cancels_pending_snapshot_until_fresh_session", processor)
        self.assertIn("disconnect_and_device_error_cancel_pending_snapshot", processor)
        self.assertIn("highest_device_id", processor)
        self.assertIn("invalidate_device", processor)
        self.assertIn("DeviceIdAlreadyRetired", processor)
        self.assertNotIn("retired: HashSet", processor)
        self.assertNotIn("retired.extend", processor)

    def test_input_event_dispatcher_connects_adapter_processor_mapping_and_router(self):
        dispatcher = (PROJECT / "src" / "input_event_dispatcher.rs").read_text(encoding="utf-8")
        self.assertIn("InputEventProcessor", dispatcher)
        self.assertIn("profile.map_event", dispatcher)
        self.assertIn("route_semantic_event", dispatcher)
        self.assertIn("dispatch_routed_event", dispatcher)
        self.assertIn("message: message.to_owned()", dispatcher)
        self.assertIn("reason: reason.map(str::to_owned)", dispatcher)
        self.assertIn("backend_failure_requires_recovery_before_dispatch_continues", dispatcher)
        self.assertIn("device_error_reason_is_preserved_for_diagnostics", dispatcher)


if __name__ == "__main__":
    unittest.main()
