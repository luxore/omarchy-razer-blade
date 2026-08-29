import "Model.js" as Model
import QtQuick
import QtQuick.Controls as Controls
import qs.Commons
import qs.Ui

FocusScope {
    id: root

    property var preferences: null
    property bool busy: false
    property var refreshOptions: []
    property var powerOptions: []
    property bool draftDisplayEnabled: false
    property string draftDisplayAc: ""
    property string draftDisplayBattery: ""
    property bool draftPowerEnabled: false
    property string draftPowerAc: ""
    property string draftPowerBattery: ""

    signal controlsRequested()
    signal displayPreferenceRequested(bool enabled, int ac, int battery)
    signal powerPreferenceRequested(bool enabled, string ac, string battery)

    function load() {
        if (!preferences)
            return ;

        draftDisplayEnabled = !!preferences.display.enabled;
        draftDisplayAc = String(preferences.display.ac);
        draftDisplayBattery = String(preferences.display.battery);
        draftPowerEnabled = !!preferences.power.enabled;
        draftPowerAc = String(preferences.power.ac);
        draftPowerBattery = String(preferences.power.battery);
    }

    function saveDisplay() {
        if (draftDisplayAc === "" || draftDisplayBattery === "")
            return ;

        displayPreferenceRequested(draftDisplayEnabled, Number(draftDisplayAc), Number(draftDisplayBattery));
    }

    function savePower() {
        if (draftPowerAc === "" || draftPowerBattery === "")
            return ;

        powerPreferenceRequested(draftPowerEnabled, draftPowerAc, draftPowerBattery);
    }

    function displaySummary() {
        if (draftDisplayAc === "" || draftDisplayBattery === "")
            return "";

        return draftDisplayAc + " Hz on AC · " + draftDisplayBattery + " Hz on battery";
    }

    function powerSummary() {
        if (draftPowerAc === "" || draftPowerBattery === "")
            return "";

        return Model.titleCase(draftPowerAc) + " on AC · " + Model.titleCase(draftPowerBattery) + " on battery. Omarchy's profile stays independent.";
    }

    implicitHeight: Math.min(preferencesColumn.implicitHeight, Style.space(560))
    onPreferencesChanged: load()
    Component.onCompleted: load()
    Keys.onEscapePressed: function(event) {
        root.controlsRequested();
        event.accepted = true;
    }

    Controls.ScrollView {
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
        Controls.ScrollBar.vertical.policy: Controls.ScrollBar.AsNeeded

        Column {
            id: preferencesColumn

            width: parent.width
            spacing: Style.space(10)

            PanelSeparator {
                foreground: Color.popups.text
            }

            PanelSectionHeader {
                text: "INTERNAL DISPLAY"
            }

            Toggle {
                width: parent.width
                label: "Automatic refresh rate"
                description: root.displaySummary()
                checked: root.draftDisplayEnabled
                enabled: !!root.preferences && root.refreshOptions.length > 0 && !root.busy
                onClicked: {
                    root.draftDisplayEnabled = !root.draftDisplayEnabled;
                    root.saveDisplay();
                }
            }

            Text {
                text: "AC power"
                textFormat: Text.PlainText
                color: Color.popups.text
                font.family: Style.font.family
                font.pixelSize: Style.font.body
            }

            ButtonGroup {
                options: root.refreshOptions
                value: root.draftDisplayAc
                enabled: !!root.preferences && !root.busy
                onChanged: function(value) {
                    root.draftDisplayAc = value;
                    root.saveDisplay();
                }
            }

            Text {
                text: "Battery power"
                textFormat: Text.PlainText
                color: Color.popups.text
                font.family: Style.font.family
                font.pixelSize: Style.font.body
            }

            ButtonGroup {
                options: root.refreshOptions
                value: root.draftDisplayBattery
                enabled: !!root.preferences && !root.busy
                onChanged: function(value) {
                    root.draftDisplayBattery = value;
                    root.saveDisplay();
                }
            }

            PanelSeparator {
                foreground: Color.popups.text
            }

            PanelSectionHeader {
                text: "BLADE PERFORMANCE"
            }

            Toggle {
                width: parent.width
                label: "Automatic Blade profile"
                description: root.powerSummary()
                checked: root.draftPowerEnabled
                enabled: !!root.preferences && !root.busy
                onClicked: {
                    root.draftPowerEnabled = !root.draftPowerEnabled;
                    root.savePower();
                }
            }

            Text {
                text: "AC power"
                textFormat: Text.PlainText
                color: Color.popups.text
                font.family: Style.font.family
                font.pixelSize: Style.font.body
            }

            ButtonGroup {
                options: root.powerOptions
                value: root.draftPowerAc
                enabled: !!root.preferences && !root.busy
                onChanged: function(value) {
                    root.draftPowerAc = value;
                    root.savePower();
                }
            }

            Text {
                text: "Battery power"
                textFormat: Text.PlainText
                color: Color.popups.text
                font.family: Style.font.family
                font.pixelSize: Style.font.body
            }

            ButtonGroup {
                options: root.powerOptions
                value: root.draftPowerBattery
                enabled: !!root.preferences && !root.busy
                onChanged: function(value) {
                    root.draftPowerBattery = value;
                    root.savePower();
                }
            }

        }

    }

}
