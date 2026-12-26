import QtQuick
import QtTest
import "../Model.js" as Model

TestCase {
    name: "Model"

    function test_charge_recovery_domain() {
        // Half-percent units keep the tolerance oracle independent of QML rounding.
        const states = [0, 1, 2, 3, 4, 5, 6];
        for (let limit = 50; limit <= 80; limit += 5) {
            for (const state of states) {
                for (let units = -1; units <= 202; ++units) {
                    const value = units === 202 ? NaN : units / 200;
                    for (let flags = 0; flags < 8; ++flags) {
                        const battery = {state: state, isPresent: !!(flags & 1), percentage: value};
                        const charge = {enabled: !!(flags & 2), threshold: limit};
                        const expected = flags === 3 && (state === 2 || state === 5)
                            && units >= 0 && units <= 2 * limit - 3;
                        const actual = Model.shouldRecoverCharge(!!(flags & 4), charge, battery, 5, 2);
                        if (actual !== expected)
                            fail("limit/state/half-percent/flags: " + [limit, state, units, flags]);
                    }
                }
            }
        }
    }

    function test_device_messages_and_action_priority() {
        const repair = "Reinstall the omarchy-razer-blade package to restore hardware access.";
        const absent = "The supported Razer Blade is not available.";
        const labels = ["", "ready", "not_found", "permission_denied", "error"];
        for (const access of labels) {
            for (const connected of [false, true]) {
                const status = {device: {access: access, connected: connected}};
                const message = access === "permission_denied" ? repair : access === "ready" ? "" : absent;
                compare(Model.deviceAccess(status), access);
                compare(Model.hardwareUnavailableMessage(status), message);
                checkHero(status, access);
                checkCapabilities(status, message);
            }
        }
        for (const status of [null, {}]) {
            compare(Model.deviceAccess(status), "");
            compare(Model.hardwareUnavailableMessage(status), "");
            compare(Model.readyCapabilityError(status), "");
            checkHero(status, "");
        }
    }

    function checkHero(status, access) {
        for (let mask = 0; mask < 16; ++mask) {
            const busy = !!(mask & 1);
            const action = mask & 2 ? "reconcile" : "";
            const loading = !!(mask & 4);
            const error = mask & 8 ? "runtime unavailable" : "";
            // Overlay higher priorities on the base device message.
            let expected = access === "ready" ? "" : "NOT CONNECTED";
            if (access === "permission_denied") expected = "DEVICE ACCESS NEEDED";
            if (error) expected = "NEEDS ATTENTION";
            if (loading && status === null) expected = "READING HARDWARE";
            if (busy) expected = action ? "APPLYING POWER PREFERENCES" : "APPLYING";
            compare(Model.heroState(busy, action, loading, status, error, access), expected);
        }
    }

    function checkCapabilities(base, hardwareMessage) {
        // All combinations of missing, available, generic and named errors.
        const access = base.device.access;
        const unavailable = access === "permission_denied" ? "DEVICE ACCESS NEEDED" : "NOT CONNECTED";
        const names = ["battery_health", "power", "fans", "display", "preferences", "power_source"];
        for (let mask = 0; mask < (1 << (2 * names.length)); ++mask) {
            const status = {device: base.device};
            let expected = "";
            for (let i = names.length - 1; i >= 0; --i) {
                const name = names[i];
                const kind = (mask >> (2 * i)) & 3;
                if (kind !== 0)
                    status[name] = {available: kind === 1, error: kind === 2 ? "" : name};
                if (kind >= 2) expected = kind === 2 ? "Unavailable" : name;
            }
            const visible = Model.readyCapabilityError(status);
            if (visible !== (access === "ready" ? expected : ""))
                fail("device/capability mask: " + [status.device.access, mask]);
            compare(Model.hardwareUnavailableMessage(status), hardwareMessage);
            const hero = access !== "ready" ? unavailable : expected ? "NEEDS ATTENTION" : "";
            compare(Model.heroState(false, "", false, status, visible, Model.deviceAccess(status)), hero);
        }
    }
}
