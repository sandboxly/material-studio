import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import MaterialStudio

// 3D shows the material in real Godot. 2D shows the selected node's full-size output.
Rectangle {
    id: root
    required property var ctl
    property bool hasSelection: false
    property int mode: 0
    property bool tile: false
    color: Theme.panel

    readonly property var meshes: [["Sphere", "sphere"], ["Cube", "cube"], ["Plane", "plane"], ["Cylinder", "cylinder"], ["Torus", "torus"]]
    readonly property var envs: [["Studio", "studio"], ["Outdoor", "outdoor"], ["Sunset", "sunset"], ["Neutral", "neutral"], ["Backlit", "backlit"]]

    FileDialog {
        id: godotDialog
        title: "Choose the Godot 4 application"
        onAccepted: root.ctl.chooseGodot(selectedFile)
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 8
        spacing: 6
        RowLayout {
            spacing: 8
            Segmented {
                options: ["3D", "2D"]
                current: root.mode
                onPicked: i => root.mode = i
            }
            Item { Layout.fillWidth: true }
            Segmented {
                objectName: "renderers"
                visible: root.mode === 0
                options: ["Forward+", "Mobile", "Compatibility"]
                current: root.ctl.renderer
                onPicked: i => root.ctl.setRendererIndex(i)
            }
            CheckBox {
                id: tileBox
                visible: root.mode === 1
                checked: root.tile
                onToggled: root.tile = checked
                contentItem: Text {
                    leftPadding: tileBox.indicator.width + 6
                    text: "Show tiled"
                    color: Theme.text
                    font.pixelSize: Theme.body
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }
        // The image area.
        Rectangle {
            id: stage
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: Theme.line
            clip: true

            function sendSize() {
                const r = Screen.devicePixelRatio;
                root.ctl.setPreviewSize(Math.round(width * r), Math.round(height * r));
            }
            onWidthChanged: resizeTimer.restart()
            onHeightChanged: resizeTimer.restart()
            Timer { id: resizeTimer; interval: 150; onTriggered: stage.sendSize() }
            Connections {
                target: root.ctl
                function onPreviewStateChanged() { if (root.ctl.previewState === "running") stage.sendSize(); }
            }

            Image {
                visible: root.mode === 0
                anchors.fill: parent
                fillMode: Image.PreserveAspectFit
                cache: false
                source: "image://ms/preview?" + root.ctl.previewRev
            }
            MouseArea {
                visible: root.mode === 0
                anchors.fill: parent
                property real lastX: 0
                property real lastY: 0
                onPressed: mouse => { lastX = mouse.x; lastY = mouse.y; }
                onPositionChanged: mouse => {
                    root.ctl.orbit(mouse.x - lastX, mouse.y - lastY);
                    lastX = mouse.x; lastY = mouse.y;
                }
                onWheel: wheel => root.ctl.dolly((wheel.pixelDelta.y !== 0 ? wheel.pixelDelta.y * 2 : wheel.angleDelta.y) / 120)
            }
            Item {
                visible: root.mode === 1
                anchors.fill: parent
                Image {
                    id: flat
                    anchors.centerIn: parent
                    readonly property real side: Math.min(parent.width, parent.height)
                    width: side
                    height: side
                    cache: false
                    smooth: true
                    fillMode: root.tile ? Image.Tile : Image.PreserveAspectFit
                    sourceSize: root.tile ? Qt.size(side / 2, side / 2) : undefined
                    source: root.hasSelection ? "image://ms/view?" + root.ctl.viewRev : ""
                }
                Text {
                    visible: !root.hasSelection
                    anchors.centerIn: parent
                    text: "Select a node to see its output"
                    color: Theme.muted
                    font.pixelSize: Theme.body
                }
            }
            // Starting or stopped: say what is happening and how to fix it.
            Rectangle {
                visible: root.mode === 0 && root.ctl.previewState !== "running"
                anchors.fill: parent
                color: Theme.line
                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(parent.width - 40, 340)
                    spacing: 10
                    Text {
                        Layout.fillWidth: true
                        text: root.ctl.previewMessage
                        color: Theme.text
                        font.pixelSize: Theme.body
                        wrapMode: Text.WordWrap
                        horizontalAlignment: Text.AlignHCenter
                    }
                    RowLayout {
                        visible: root.ctl.previewState === "stopped"
                        Layout.alignment: Qt.AlignHCenter
                        TextButton { text: "Restart preview"; onClicked: root.ctl.restartPreview() }
                        TextButton { text: "Choose Godot"; onClicked: godotDialog.open() }
                    }
                }
            }
        }
        RowLayout {
            visible: root.mode === 0
            spacing: 8
            DarkCombo {
                Layout.preferredWidth: 100
                model: root.meshes.map(m => m[0])
                currentIndex: root.meshes.findIndex(m => m[1] === root.ctl.previewMesh)
                onActivated: i => root.ctl.setMesh(root.meshes[i][1])
            }
            DarkCombo {
                Layout.preferredWidth: 100
                model: root.envs.map(m => m[0])
                currentIndex: root.envs.findIndex(m => m[1] === root.ctl.previewEnvironment)
                onActivated: i => root.ctl.setEnvironment(root.envs[i][1])
            }
            DarkCombo {
                Layout.preferredWidth: 76
                model: ["1×", "2×", "4×", "8×"]
                currentIndex: [1, 2, 4, 8].indexOf(root.ctl.previewUvScale)
                onActivated: i => root.ctl.setUvScale(Math.pow(2, i))
            }
            Item { Layout.fillWidth: true }
        }
        Text {
            visible: root.mode === 0
            Layout.fillWidth: true
            text: root.ctl.previewState === "running" ? root.ctl.previewMessage : ""
            color: Theme.muted
            font.pixelSize: Theme.small
            elide: Text.ElideRight
        }
    }
}
