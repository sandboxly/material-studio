import QtQuick
import QtQuick.Controls
import MaterialStudio

// Search to add a node at the cursor (Tab or right-click on the canvas).
Popup {
    id: pop
    property var defs: []
    property real worldX: 0
    property real worldY: 0
    signal chosen(string kind, real x, real y)
    width: 240
    height: 300
    padding: 6
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Theme.panel; border.color: Theme.line; radius: 3 }
    function matches() {
        const q = search.text.toLowerCase();
        return defs.filter(d => d.label.toLowerCase().includes(q));
    }
    onOpened: { search.text = ""; search.forceActiveFocus(); }
    TextField {
        id: search
        width: parent.width
        placeholderText: "Search nodes"
        placeholderTextColor: Theme.muted
        color: Theme.text
        font.pixelSize: Theme.body
        background: Rectangle { color: Theme.raised; radius: 3 }
        Keys.onReturnPressed: {
            const m = pop.matches();
            if (m.length > 0) { pop.chosen(m[0].kind, pop.worldX, pop.worldY); pop.close(); }
        }
    }
    ListView {
        y: search.height + 4
        width: parent.width
        height: parent.height - y
        clip: true
        model: { search.text; return pop.matches(); }
        delegate: ItemDelegate {
            id: row
            required property var modelData
            width: ListView.view.width
            height: 26
            hoverEnabled: true
            contentItem: Text {
                text: row.modelData.label
                color: Theme.text
                font.pixelSize: Theme.body
                verticalAlignment: Text.AlignVCenter
            }
            background: Rectangle { color: row.hovered ? Theme.raised : "transparent" }
            onClicked: { pop.chosen(modelData.kind, pop.worldX, pop.worldY); pop.close(); }
        }
    }
}
