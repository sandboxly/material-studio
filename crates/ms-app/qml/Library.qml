import QtQuick
import QtQuick.Controls
import MaterialStudio

// The node catalogue. Clicking adds a node to the middle of the canvas.
Rectangle {
    id: root
    property var defs: []
    signal chosen(string kind)
    color: Theme.panel
    ListView {
        anchors.fill: parent
        anchors.topMargin: 6
        clip: true
        model: root.defs
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        section.property: "category"
        section.delegate: Text {
            required property string section
            width: ListView.view.width
            leftPadding: 12
            topPadding: 12
            bottomPadding: 4
            text: section
            color: Theme.muted
            font.pixelSize: Theme.small + 1
        }
        delegate: ItemDelegate {
            id: entry
            required property var modelData
            width: ListView.view.width
            height: 26
            hoverEnabled: true
            leftPadding: 12
            contentItem: Text {
                text: entry.modelData.label
                color: Theme.text
                font.pixelSize: Theme.body
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }
            background: Rectangle { color: entry.hovered ? Theme.raised : "transparent" }
            onClicked: root.chosen(modelData.kind)
        }
    }
}
