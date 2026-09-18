import "Model.js" as Model
import QtQuick
import QtQuick.Effects
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Services.UPower
import qs.Commons
import qs.Ui

Panel {
    id: root

    property var status: null
    property string currentTab: "controls"
    property string statusError: ""
    property string actionError: ""
    property string automationError: ""
    property string actionKind: ""
    property bool loading: false
    property bool pendingReconcile: false
    property bool initialReconcileDone: false
    property bool statusTimedOut: false
    property bool actionTimedOut: false
    property bool statusStarted: false
    property bool actionStarted: false
    readonly property string helperPath: "/usr/bin/omarchy-razer-blade"
    readonly property int maximumHelperOutput: 65536
    readonly property var power: Model.capability(status, "power")
    readonly property var fans: Model.capability(status, "fans")
    readonly property var charge: Model.capability(status, "battery_health")
    readonly property var display: Model.capability(status, "display")
    readonly property var preferences: Model.capability(status, "preferences")
    readonly property var powerSource: Model.capability(status, "power_source")
    readonly property string deviceAccess: Model.deviceAccess(status)
    readonly property string visibleError: actionError !== "" ? actionError : (automationError !== "" ? automationError : statusError)
    readonly property string powerMode: Model.powerMode(power)
    readonly property bool ready: deviceAccess === "ready"
    readonly property bool chargeRecoveryNeeded: ready && Model.shouldRecoverCharge(UPower.onBattery, charge, UPower.displayDevice, UPowerDeviceState.PendingCharge, UPowerDeviceState.Discharging)
    readonly property bool busy: actionProc.running
    readonly property var powerOptions: [{
        "value": "balanced",
        "label": "Balanced"
    }, {
        "value": "gaming",
        "label": "Gaming"
    }, {
        "value": "creator",
        "label": "Creator"
    }, {
        "value": "silent",
        "label": "Silent"
    }]
    readonly property var fanOptions: [{
        "value": "auto",
        "label": "Auto"
    }, {
        "value": "max",
        "label": "Max · 5000 RPM"
    }]
    readonly property var refreshOptions: display && display.available_refresh_hz ? display.available_refresh_hz.map(function(hz) {
        return {
            "value": String(hz),
            "label": hz + " Hz"
        };
    }) : []
    readonly property var thresholdOptions: [50, 55, 60, 65, 70, 75, 80].map(function(value) {
        return {
            "value": String(value),
            "label": value + "%"
        };
    })

    function showControls() {
        currentTab = "controls";
        Qt.callLater(keyCatcher.forceActiveFocus);
    }

    function showPreferences() {
        currentTab = "preferences";
        Qt.callLater(preferencesPane.forceActiveFocus);
    }

    function missingRuntimeMessage() {
        return String(statusStderr.text || "Razer Blade runtime unavailable. Install the omarchy-razer-blade package.").trim();
    }

    function finishStatusIfStillLoading() {
        if (!root.loading)
            return ;
        if (statusProc.running)
            statusProc.running = false;
        root.loading = false;
        if (root.statusTimedOut) {
            root.status = null;
            root.statusError = "Razer Blade status timed out";
            return ;
        }
        if (!root.status)
            root.statusError = root.missingRuntimeMessage();
    }

    function finishActionIfStillRunning() {
        if (root.actionKind === "")
            return ;
        if (actionProc.running)
            actionProc.running = false;
        var message = root.actionTimedOut ? "Razer Blade action timed out" : "Razer Blade runtime unavailable. Install the omarchy-razer-blade package.";
        if (root.actionKind === "reconcile")
            root.automationError = message;
        else
            root.actionError = message;
        root.actionKind = "";
        root.refresh();
    }

    function refresh() {
        if (statusProc.running)
            return ;

        loading = true;
        statusTimedOut = false;
        statusStarted = false;
        statusProc.running = true;
        statusStartWatchdog.restart();
    }

    function applyStatus(raw) {
        if (String(raw || "").length > maximumHelperOutput) {
            status = null;
            statusError = "Razer Blade runtime returned oversized output";
            return ;
        }
        var parsed = Model.parseStatus(raw);
        if (!parsed.ok) {
            status = null;
            statusError = parsed.error;
            return ;
        }
        status = parsed.value;
        statusError = Model.readyCapabilityError(status);
        if (ready && !initialReconcileDone) {
            initialReconcileDone = true;
            Qt.callLater(scheduleReconcile);
        }
    }

    function runCommand(args, kind) {
        if (actionProc.running) {
            if (kind === "reconcile")
                pendingReconcile = true;

            return ;
        }
        actionKind = kind;
        actionTimedOut = false;
        if (kind !== "reconcile")
            actionError = "";

        actionProc.command = [helperPath].concat(args);
        actionStarted = false;
        actionProc.running = true;
        actionStartWatchdog.restart();
    }

    function runSet(args) {
        runCommand(["set"].concat(args), "manual");
    }

    function runCharge(enabled, threshold) {
        runSet(["charge", enabled ? "on" : "off", "--threshold", String(threshold)]);
    }

    function saveDisplayPreference(enabled, ac, battery) {
        runCommand(["preferences", "display", "--enabled", enabled ? "on" : "off", "--ac", String(ac), "--battery", String(battery)], "preference");
    }

    function savePowerPreference(enabled, ac, battery) {
        runCommand(["preferences", "power", "--enabled", enabled ? "on" : "off", "--ac", ac, "--battery", battery], "preference");
    }

    function scheduleReconcile() {
        if (actionProc.running) {
            pendingReconcile = true;
            return ;
        }
        runCommand(["reconcile"], "reconcile");
    }

    function heroMeta() {
        var attention = Model.heroState(busy, actionKind, loading, status, visibleError, deviceAccess);
        if (attention !== "")
            return attention;

        return Model.titleCase(powerMode) + " · " + (display ? display.refresh_hz + " HZ" : "DISPLAY UNAVAILABLE");
    }

    function powerSourceLabel() {
        if (powerSource === "ac")
            return "AC";

        if (powerSource === "battery")
            return "BATTERY";

        return "";
    }

    function tooltip() {
        if (!ready)
            return "Razer Blade controls unavailable";

        return Model.titleCase(powerMode) + " · " + (display ? display.refresh_hz + " Hz" : "display unavailable");
    }

    moduleName: "io.github.luxore.razer-blade"
    ipcTarget: moduleName
    implicitWidth: button.implicitWidth
    implicitHeight: button.implicitHeight
    Component.onCompleted: refresh()
    Component.onDestruction: {
        if (statusProc.running)
            statusProc.signal(9);
        if (actionProc.running)
            actionProc.signal(9);
    }
    onOpenedChanged: {
        if (opened)
            refresh();

    }

    Connections {
        function onOnBatteryChanged() {
            if (root.ready)
                root.scheduleReconcile();
        }

        target: UPower
    }

    Connections {
        function onRawEvent(event) {
            if (!event || !event.name)
                return;
            if (String(event.name) !== "configreloaded")
                return;
            if (root.ready)
                compositorReloadDebounce.restart();
        }

        target: Hyprland
    }

    Process {
        id: statusProc

        command: [root.helperPath, "status"]
        onStarted: {
            root.statusStarted = true;
            statusDeadline.restart();
        }
        onExited: function(exitCode) {
            statusDeadline.stop();
            statusKillDeadline.stop();
            root.loading = false;
            if (root.statusTimedOut) {
                root.status = null;
                root.statusError = "Razer Blade status timed out";
            } else if (exitCode !== 0) {
                root.status = null;
                root.statusError = String(statusStderr.text || "Razer Blade runtime unavailable. Install the omarchy-razer-blade package.").trim();
            }
        }

        stdout: StdioCollector {
            waitForEnd: true
            onStreamFinished: if (!root.statusTimedOut) root.applyStatus(text)
        }

        stderr: StdioCollector {
            id: statusStderr

            waitForEnd: true
        }

    }

    Process {
        id: actionProc

        onStarted: {
            root.actionStarted = true;
            actionDeadline.restart();
        }
        onExited: function(exitCode) {
            actionDeadline.stop();
            actionKillDeadline.stop();
            var failed = exitCode !== 0 || root.actionTimedOut;
            var message = root.actionTimedOut ? "Razer Blade action timed out" : String(actionStderr.text || "Action failed").trim();
            if (root.actionKind === "reconcile")
                root.automationError = failed ? message : "";
            else
                root.actionError = failed ? message : "";
            root.refresh();
            var reconcile = root.pendingReconcile;
            root.pendingReconcile = false;
            root.actionKind = "";
            if (reconcile)
                Qt.callLater(root.scheduleReconcile);

        }

        stderr: StdioCollector {
            id: actionStderr

            waitForEnd: true
        }

        // The package helper caps each stream; drain successful JSON that this
        // panel does not consume instead of retaining it in QProcess.
        stdout: SplitParser {
        }

    }

    Timer {
        id: statusDeadline

        interval: 4000
        onTriggered: {
            if (!statusProc.running)
                return ;
            root.statusTimedOut = true;
            statusProc.signal(15);
            statusKillDeadline.restart();
        }
    }

    Timer {
        id: statusKillDeadline

        interval: 250
        onTriggered: {
            if (statusProc.running)
                statusProc.signal(9);
        }
    }

    Timer {
        id: actionDeadline

        interval: 8000
        onTriggered: {
            if (!actionProc.running)
                return ;
            root.actionTimedOut = true;
            actionProc.signal(15);
            actionKillDeadline.restart();
        }
    }

    Timer {
        id: actionKillDeadline

        interval: 250
        onTriggered: {
            if (actionProc.running)
                actionProc.signal(9);
        }
    }

    Timer {
        interval: 5000
        running: root.opened
        repeat: true
        onTriggered: root.refresh()
    }

    Timer {
        id: statusStartWatchdog

        interval: 250
        onTriggered: {
            if (!root.loading || root.statusStarted)
                return ;
            root.finishStatusIfStillLoading();
        }
    }

    Timer {
        id: actionStartWatchdog

        interval: 250
        onTriggered: {
            if (root.actionKind === "" || root.actionStarted)
                return ;
            root.finishActionIfStillRunning();
        }
    }

    Timer {
        id: compositorReloadDebounce

        interval: 250
        onTriggered: {
            if (root.ready)
                root.scheduleReconcile();
        }
    }

    // UPower also reports charge drift while AC stays connected. Reconcile a
    // stalled battery even with the panel closed, at most once per minute.
    Timer {
        interval: 60000
        running: root.chargeRecoveryNeeded
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            if (!root.busy)
                root.scheduleReconcile();
        }
    }

    BarIconButton {
        id: button

        anchors.fill: parent
        bar: root.bar
        tooltipText: root.tooltip()
        onPressed: root.toggle()

        iconComponent: Component {
            RazerIcon {
                color: root.barForeground
            }

        }

    }

    KeyboardPanel {
        id: panel

        anchorItem: button
        owner: root
        bar: root.bar
        open: root.opened
        focusTarget: !root.ready || root.currentTab === "controls" ? keyCatcher : preferencesPane
        contentWidth: panel.fittedContentWidth(Style.space(430))
        contentHeight: panel.fittedContentHeight(content.implicitHeight, Style.space(680))

        PanelKeyCatcher {
            id: keyCatcher

            anchors.fill: parent
            blocked: root.ready && root.currentTab !== "controls"
            onMoveRequested: function(dx, dy) {
                if (root.ready)
                    controlsPane.moveCursor(dx, dy);
            }
            onActivateRequested: {
                if (root.ready)
                    controlsPane.activateCursor();
            }
            onCloseRequested: root.close()
            onTabRequested: function(direction) {
                root.switchPanel(direction);
            }
            onTextKey: function(text) {
                if (root.ready && text.toLowerCase() === "s")
                    root.showPreferences();

            }

            Column {
                id: content

                width: parent.width
                spacing: Style.space(12)

                PanelHero {
                    title: "Razer Blade"
                    meta: root.heroMeta()
                    detail: root.powerSourceLabel()
                    foreground: root.barForeground

                    iconComponent: Component {
                        RazerIcon {
                            iconSize: Style.font.display
                            color: root.barForeground
                        }

                    }

                }

                ButtonGroup {
                    visible: root.ready
                    options: [{
                        "value": "controls",
                        "label": "Controls"
                    }, {
                        "value": "preferences",
                        "label": "Automation"
                    }]
                    value: root.currentTab
                    foreground: root.barForeground
                    background: root.bar.background
                    focusable: false
                    onChanged: function(value) {
                        if (value === "preferences")
                            root.showPreferences();
                        else
                            root.showControls();
                    }
                }

                Text {
                    visible: root.visibleError !== ""
                    width: parent.width
                    text: root.visibleError
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: root.bar ? root.bar.urgent : Color.urgent
                    font.family: root.bar ? root.bar.fontFamily : Style.font.family
                    font.pixelSize: Style.font.bodySmall
                }

                Text {
                    visible: Model.hardwareUnavailableMessage(root.status) !== ""
                    width: parent.width
                    text: Model.hardwareUnavailableMessage(root.status)
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: root.barForeground
                    opacity: 0.72
                    font.family: root.bar ? root.bar.fontFamily : Style.font.family
                    font.pixelSize: Style.font.bodySmall
                }

                ControlsPane {
                    id: controlsPane

                    width: parent.width
                    visible: root.ready && root.currentTab === "controls"
                    power: root.power
                    fans: root.fans
                    charge: root.charge
                    display: root.display
                    busy: root.busy
                    powerOptions: root.powerOptions
                    fanOptions: root.fanOptions
                    refreshOptions: root.refreshOptions
                    thresholdOptions: root.thresholdOptions
                    onActionRequested: function(args) {
                        root.runSet(args);
                    }
                    onChargeRequested: function(enabled, threshold) {
                        root.runCharge(enabled, threshold);
                    }
                }

                PreferencesPane {
                    id: preferencesPane

                    width: parent.width
                    visible: root.ready && root.currentTab === "preferences"
                    preferences: root.preferences
                    busy: root.busy
                    refreshOptions: root.refreshOptions
                    powerOptions: root.powerOptions
                    onControlsRequested: root.showControls()
                    onDisplayPreferenceRequested: function(enabled, ac, battery) {
                        root.saveDisplayPreference(enabled, ac, battery);
                    }
                    onPowerPreferenceRequested: function(enabled, ac, battery) {
                        root.savePowerPreference(enabled, ac, battery);
                    }
                }

            }

        }

    }

    component RazerIcon: Item {
        property real iconSize: Style.font.icon
        required property color color

        width: iconSize
        height: iconSize
        implicitWidth: iconSize
        implicitHeight: iconSize

        Image {
            id: sourceImage

            anchors.fill: parent
            source: Qt.resolvedUrl("assets/razer.svg")
            sourceSize.width: Math.round(Math.min(width, height) * Screen.devicePixelRatio)
            sourceSize.height: Math.round(Math.min(width, height) * Screen.devicePixelRatio)
            fillMode: Image.PreserveAspectFit
            smooth: true
            visible: false
            layer.enabled: true
        }

        MultiEffect {
            anchors.fill: sourceImage
            source: sourceImage
            colorization: 1
            colorizationColor: parent.color
        }

    }

}
