import QtQuick
import QtTest
import "../Model.js" as Model

TestCase {
    name: "Model"

    function test_permission_denied_is_a_distinct_device_state() {
        var status = {
            "device": {
                "connected": true,
                "access": "permission_denied"
            }
        };

        compare(Model.deviceAccess(status), "permission_denied");
    }

    function test_missing_status_has_no_device_state() {
        compare(Model.deviceAccess(null), "");
    }

    function test_charge_recovery_data() {
        return [
            {tag: "stalled at 74", ac: true, enabled: true, present: true, state: 5, percentage: 0.74, expected: true},
            {tag: "already charging", ac: true, enabled: true, present: true, state: 1, percentage: 0.74, expected: false},
            {tag: "draining on AC", ac: true, enabled: true, present: true, state: 2, percentage: 0.74, expected: true},
            {tag: "draining on battery", ac: false, enabled: true, present: true, state: 2, percentage: 0.74, expected: false},
            {tag: "on battery", ac: false, enabled: true, present: true, state: 5, percentage: 0.74, expected: false},
            {tag: "limiter off", ac: true, enabled: false, present: true, state: 5, percentage: 0.74, expected: false},
            {tag: "gauge tolerance", ac: true, enabled: true, present: true, state: 5, percentage: 0.79, expected: false},
            {tag: "at limit", ac: true, enabled: true, present: true, state: 5, percentage: 0.80, expected: false},
            {tag: "unknown state", ac: true, enabled: true, present: true, state: 0, percentage: 0.74, expected: false},
            {tag: "missing battery", ac: true, enabled: true, present: false, state: 5, percentage: 0.74, expected: false},
            {tag: "invalid percentage", ac: true, enabled: true, present: true, state: 5, percentage: NaN, expected: false}
        ];
    }

    function test_charge_recovery(data) {
        var charge = {enabled: data.enabled, threshold: 80};
        var battery = {isPresent: data.present, state: data.state, percentage: data.percentage};
        compare(Model.shouldRecoverCharge(!data.ac, charge, battery, 5, 2), data.expected);
    }

    function test_missing_helper_does_not_claim_the_blade_is_absent() {
        compare(Model.hardwareUnavailableMessage(null), "");
        compare(Model.readyCapabilityError(null), "");
        compare(Model.heroState(false, "", false, null, "Razer Blade runtime unavailable. Install the omarchy-razer-blade package.", ""), "NEEDS ATTENTION");
    }

    function test_permission_denied_uses_the_package_repair_copy() {
        var status = {
            "device": {
                "connected": true,
                "access": "permission_denied"
            },
            "power": {
                "available": false,
                "error": "Razer Blade controls need device access; reinstall the omarchy-razer-blade package"
            }
        };

        compare(Model.hardwareUnavailableMessage(status), "Reinstall the omarchy-razer-blade package to restore hardware access.");
        compare(Model.readyCapabilityError(status), "");
        compare(Model.heroState(false, "", false, status, "", "permission_denied"), "DEVICE ACCESS NEEDED");
    }

    function test_disconnected_device_is_named_as_unavailable() {
        var status = {
            "device": {
                "connected": false,
                "access": "not_found"
            },
            "power": {
                "available": false,
                "error": "Razer Blade 15 (2023) HID interface was not found"
            }
        };

        compare(Model.hardwareUnavailableMessage(status), "The supported Razer Blade is not available.");
        compare(Model.readyCapabilityError(status), "");
        compare(Model.heroState(false, "", false, status, "", "not_found"), "NOT CONNECTED");
    }

    function test_ready_capability_errors_stay_visible() {
        var status = {
            "device": {
                "connected": true,
                "access": "ready"
            },
            "display": {
                "available": false,
                "error": "active internal display not found"
            }
        };

        compare(Model.hardwareUnavailableMessage(status), "");
        compare(Model.readyCapabilityError(status), "active internal display not found");
        compare(Model.heroState(false, "", false, status, "active internal display not found", "ready"), "NEEDS ATTENTION");
    }
}
