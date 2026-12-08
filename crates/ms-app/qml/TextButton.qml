import QtQuick
import QtQuick.Controls
import MaterialStudio

Button {
    id: b
    property bool primary: false
    hoverEnabled: true
    padding: 6
    leftPadding: 11
    rightPadding: 11
    font.pixelSize: Theme.body
    contentItem: Text {
        text: b.text
        font: b.font
        color: !b.enabled ? "#7d7d7d" : (b.primary ? "#1d1d1d" : Theme.text)
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    background: Rectangle {
        radius: 3
        color: b.primary ? (b.enabled ? Theme.selection : Theme.raised)
                         : (b.down || b.hovered) && b.enabled ? Theme.hover : Theme.raised
        border.width: b.visualFocus ? 2 : 0
        border.color: Theme.selection
    }
}
