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
}
