import QtQuick
import QtQuick.Controls
import MaterialStudio

// One choice from a short list, all options visible.
Row {
    id: root
    property var options: []
    property int current: 0
    signal picked(int index)
    spacing: 1
    Repeater {
        model: root.options
        Button {
            id: seg
            required property int index
            required property string modelData
            hoverEnabled: true
            padding: 5
            leftPadding: 9
            rightPadding: 9
            contentItem: Text {
                text: seg.modelData
                font.pixelSize: Theme.small + 1
                color: seg.index === root.current ? "#1d1d1d" : Theme.text
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }
            background: Rectangle {
                color: seg.index === root.current ? Theme.selection : seg.hovered ? Theme.hover : Theme.raised
                border.width: seg.visualFocus ? 2 : 0
                border.color: Theme.text
            }
            onClicked: root.picked(index)
        }
    }
}
