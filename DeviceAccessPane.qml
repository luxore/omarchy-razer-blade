import QtQuick
import qs.Commons
import qs.Ui

Column {
    id: root

    property color foreground: Color.foreground
    property color background: Color.background
    property bool busy: false

    signal authorizeRequested()

    spacing: Style.space(8)

    Text {
        width: parent.width
        text: "Allow hardware access"
        textFormat: Text.PlainText
        color: root.foreground
        font.family: Style.font.family
        font.pixelSize: Style.font.heading
        font.bold: true
    }

    Text {
        width: parent.width
        text: "One authorization lets your local session control this Blade. It installs a rule for USB device 1532:029e only."
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: root.foreground
        opacity: 0.72
        font.family: Style.font.family
        font.pixelSize: Style.font.bodySmall
    }

    Button {
        width: parent.width
        text: root.busy ? "Waiting for authorization…" : "Authorize hardware access"
        foreground: root.foreground
        background: root.background
        active: true
        bordered: true
        enabled: !root.busy
        onClicked: root.authorizeRequested()
    }
}
