import "Model.js" as Model
import QtQuick
import qs.Commons
import qs.Ui

Column {
    id: root

    property var power: null
    property var fans: null
    property var charge: null
    property var display: null
    property bool busy: false
    property var powerOptions: []
    property var fanOptions: []
    property var refreshOptions: []
    property var thresholdOptions: []
    property int focusSection: 0
    property int cursorIndex: 0
    readonly property string powerMode: Model.powerMode(power)
    readonly property string fanPreset: !fans ? "" : fans.mode === "auto" ? "auto" : fans.zone_1_setpoint_rpm === 5000 && fans.zone_2_setpoint_rpm === 5000 ? "max" : ""
    readonly property string refreshRate: display ? String(display.refresh_hz) : ""

    signal actionRequested(var args)
    signal chargeRequested(bool enabled, int threshold)

    function sectionLength(section) {
        if (section === 0)
            return powerOptions.length;

        if (section === 1)
            return fanOptions.length;

        if (section === 2)
            return refreshOptions.length;

        if (section === 3)
            return 1;

        if (section === 4)
            return thresholdOptions.length;

        return 1;
    }

    function moveCursor(dx, dy) {
        if (dy !== 0) {
            focusSection = Math.max(0, Math.min(4, focusSection + dy));
            cursorIndex = Math.min(cursorIndex, Math.max(0, sectionLength(focusSection) - 1));
            return ;
        }
        if (dx !== 0)
            cursorIndex = Math.max(0, Math.min(sectionLength(focusSection) - 1, cursorIndex + dx));

    }

    function activateCursor() {
        if (focusSection === 0 && powerOptions.length)
            actionRequested(["power", powerOptions[cursorIndex].value]);
        else if (focusSection === 1 && fans)
            actionRequested(["fan", fanOptions[cursorIndex].value]);
        else if (focusSection === 2 && refreshOptions.length)
            actionRequested(["refresh", refreshOptions[cursorIndex].value]);
        else if (focusSection === 3 && charge)
            chargeRequested(!charge.enabled, charge.threshold);
        else if (focusSection === 4 && charge)
            chargeRequested(charge.enabled, Number(thresholdOptions[cursorIndex].value));
    }

    function setCursor(section, index) {
        focusSection = section;
        cursorIndex = index;
    }

    spacing: Style.space(12)

    PanelSeparator {
        foreground: Color.popups.text
    }

    Column {
        width: parent.width
        spacing: Style.space(8)

        PanelSectionHeader {
            text: "BLADE PERFORMANCE"
        }

        ButtonGroup {
            options: root.powerOptions
            value: root.powerMode
            enabled: !!root.power && !root.busy
            cursorIndex: root.focusSection === 0 ? root.cursorIndex : -1
            focusable: false
            onChanged: function(value) {
                root.actionRequested(["power", value]);
            }
            onHovered: function(index, hovered) {
                if (hovered)
                    root.setCursor(0, index);

            }
        }

    }

    PanelSeparator {
        foreground: Color.popups.text
    }

    Column {
        width: parent.width
        spacing: Style.space(8)

        PanelSectionHeader {
            text: "COOLING"
        }

        ButtonGroup {
            options: root.fanOptions
            value: root.fanPreset
            enabled: !!root.fans && !root.busy
            cursorIndex: root.focusSection === 1 ? root.cursorIndex : -1
            focusable: false
            onChanged: function(value) {
                root.actionRequested(["fan", value]);
            }
            onHovered: function(index, hovered) {
                if (hovered)
                    root.setCursor(1, index);

            }
        }

    }

    PanelSeparator {
        foreground: Color.popups.text
    }

    Column {
        width: parent.width
        spacing: Style.space(8)

        PanelSectionHeader {
            text: "INTERNAL DISPLAY"
        }

        ButtonGroup {
            options: root.refreshOptions
            value: root.refreshRate
            enabled: !!root.display && !root.busy
            cursorIndex: root.focusSection === 2 ? root.cursorIndex : -1
            focusable: false
            onChanged: function(value) {
                root.actionRequested(["refresh", value]);
            }
            onHovered: function(index, hovered) {
                if (hovered)
                    root.setCursor(2, index);

            }
        }

    }

    PanelSeparator {
        foreground: Color.popups.text
    }

    Column {
        width: parent.width
        spacing: Style.space(8)

        PanelSectionHeader {
            text: "BATTERY HEALTH"
        }

        Item {
            width: parent.width
            implicitHeight: Math.max(chargeHeader.implicitHeight, chargeSwitch.implicitHeight)

            Text {
                id: chargeHeader

                text: "Charge limit"
                textFormat: Text.PlainText
                color: Color.popups.text
                font.family: Style.font.family
                font.pixelSize: Style.font.body
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
            }

            ToggleSwitch {
                id: chargeSwitch

                checked: root.charge ? root.charge.enabled : false
                busy: root.busy
                enabled: !!root.charge && !root.busy
                hasCursor: root.focusSection === 3
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                onHovered: function(hovered) {
                    if (hovered)
                        root.setCursor(3, 0);

                }
                onToggled: {
                    if (root.charge)
                        root.chargeRequested(!root.charge.enabled, root.charge.threshold);

                }
            }

        }

        ButtonGroup {
            options: root.thresholdOptions
            value: root.charge ? String(root.charge.threshold) : ""
            enabled: !!root.charge && !root.busy
            fontSize: Style.font.bodySmall
            cursorIndex: root.focusSection === 4 ? root.cursorIndex : -1
            focusable: false
            onChanged: function(value) {
                if (root.charge)
                    root.chargeRequested(root.charge.enabled, Number(value));

            }
            onHovered: function(index, hovered) {
                if (hovered)
                    root.setCursor(4, index);

            }
        }

    }

}
