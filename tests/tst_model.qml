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
}
