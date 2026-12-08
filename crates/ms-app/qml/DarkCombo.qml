import QtQuick
import QtQuick.Controls
import MaterialStudio

ComboBox {
    id: c
    implicitHeight: 28
    font.pixelSize: Theme.body
    contentItem: Text {
        leftPadding: 9
        rightPadding: c.indicator.width + 4
        text: c.displayText
        font: c.font
        color: Theme.text
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    indicator: Text {
        x: c.width - width - 8
        y: (c.height - height) / 2
        text: "▾"
        color: Theme.muted
        font.pixelSize: Theme.body
    }
    background: Rectangle {
        radius: 3
        color: c.hovered ? Theme.hover : Theme.raised
        border.width: c.visualFocus ? 2 : 0
        border.color: Theme.selection
    }
    delegate: ItemDelegate {
        id: d
        required property int index
        required property var modelData
        width: c.width
        highlighted: c.highlightedIndex === index
        contentItem: Text {
            text: d.modelData
            color: Theme.text
            font: c.font
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle { color: d.highlighted ? Theme.hover : Theme.raised }
    }
    popup.background: Rectangle { color: Theme.raised; border.color: Theme.line }
}
