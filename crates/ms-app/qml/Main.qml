import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import MaterialStudio

ApplicationWindow {
    id: win
    width: 1500
    height: 920
    minimumWidth: 1000
    minimumHeight: 640
    visible: true
    title: (controller.dirty ? "* " : "") + controller.documentName + " - Material Studio"
    color: Theme.line

    property var graph: ({ nodes: [], edges: [] })
    property var catalogue: []
    property var defsByKind: ({})
    property var afterSave: null
    property bool closingConfirmed: false

    Controller {
        id: controller
        onGraphJsonChanged: win.graph = JSON.parse(graphJson)
        // Requests from an MCP client such as Claude Code.
        onUiRequested: request => {
            const r = JSON.parse(request);
            if (r.select !== undefined) nodes.select(r.select);
            if (r.panel !== undefined) previewPanel.mode = r.panel === "2d" ? 1 : 0;
            if (r.tiled !== undefined) previewPanel.tile = r.tiled;
            if (r.frame_all) Qt.callLater(nodes.frameAll);
        }
    }

    Component.onCompleted: {
        catalogue = JSON.parse(controller.catalogueJson);
        const m = {};
        for (const d of catalogue) m[d.kind] = d;
        defsByKind = m;
        controller.start();
        firstFrame.start();
    }

    // Used to review the UI without a person at the screen: MS_SCREENSHOT=out.png.
    Timer {
        running: controller.screenshotPath !== ""
        interval: 7000
        onTriggered: shellItem.grabToImage(r => { r.saveToFile(controller.screenshotPath); Qt.quit(); })
    }

    // Layout settles after the first polish, so the canvas size isn't known until then.
    Timer { id: firstFrame; interval: 120; onTriggered: nodes.frameAll() }

    Loader {
        active: controller.testEnv("MS_UITEST") !== ""
        sourceComponent: UiTest { window: win; ctl: controller; canvas: nodes; shell: shellItem; preview: previewPanel; params: paramPanel; addPopup: addNodePopup }
    }

    function runGuarded(action) {
        if (!controller.dirty) { action(); return; }
        afterSave = action;
        unsaved.open();
    }
    function save(then) {
        if (controller.save()) { if (then) then(); return; }
        afterSave = then;
        saveDialog.open();
    }

    onClosing: close => {
        if (closingConfirmed || !controller.dirty) return;
        close.accepted = false;
        runGuarded(() => { closingConfirmed = true; win.close(); });
    }

    Shortcut { sequences: [StandardKey.Undo]; onActivated: controller.undo() }
    Shortcut { sequences: [StandardKey.Redo]; onActivated: controller.redo() }
    Shortcut { sequences: [StandardKey.Save]; onActivated: win.save(null) }
    Shortcut { sequences: [StandardKey.Open]; onActivated: win.runGuarded(() => openDialog.open()) }
    Shortcut { sequences: [StandardKey.New]; onActivated: win.runGuarded(() => { controller.newDocument(); Qt.callLater(nodes.frameAll); }) }

    FileDialog {
        id: openDialog
        title: "Open material"
        nameFilters: ["Material graph (*.msgraph)"]
        onAccepted: { controller.openFile(selectedFile); Qt.callLater(nodes.frameAll); }
    }
    FileDialog {
        id: saveDialog
        title: "Save material"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "msgraph"
        nameFilters: ["Material graph (*.msgraph)"]
        onAccepted: {
            if (controller.saveAs(selectedFile) && win.afterSave) { const f = win.afterSave; win.afterSave = null; f(); }
        }
        onRejected: win.afterSave = null
    }
    ColorDialog {
        id: colorDialog
        property var callback: null
        onAccepted: if (callback) callback([selectedColor.r, selectedColor.g, selectedColor.b, selectedColor.a])
    }
    function pickColor(rgba, cb) {
        colorDialog.selectedColor = Qt.rgba(rgba[0], rgba[1], rgba[2], rgba[3]);
        colorDialog.callback = cb;
        colorDialog.open();
    }
    MessageDialog {
        id: unsaved
        text: "Save changes to " + controller.documentName + "?"
        informativeText: "Your changes will be lost if you don't save them."
        buttons: MessageDialog.Save | MessageDialog.Discard | MessageDialog.Cancel
        onButtonClicked: (button, role) => {
            const action = win.afterSave;
            if (button === MessageDialog.Save) { win.afterSave = null; win.save(action); }
            else if (button === MessageDialog.Discard) { win.afterSave = null; if (action) action(); }
            else win.afterSave = null;
        }
    }
    ExportDialog { id: exportDialog; ctl: controller }
    AddNodePopup {
        id: addNodePopup
        defs: win.catalogue
        onChosen: (kind, x, y) => {
            const id = controller.addNode(kind, x, y);
            if (id >= 0) Qt.callLater(() => nodes.select(id));
        }
    }

    ColumnLayout {
    id: shellItem
    anchors.fill: parent
    spacing: 0

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 42
        color: Theme.panel
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            spacing: 6
            TextButton { text: "New"; onClicked: win.runGuarded(() => { controller.newDocument(); Qt.callLater(nodes.frameAll); }) }
            TextButton { text: "Open"; onClicked: win.runGuarded(() => openDialog.open()) }
            TextButton { text: "Save"; onClicked: win.save(null) }
            Item { width: 10 }
            TextButton { text: "Undo"; enabled: controller.canUndo; onClicked: controller.undo() }
            TextButton { text: "Redo"; enabled: controller.canRedo; onClicked: controller.redo() }
            Item { width: 10 }
            TextButton { text: "Frame all"; onClicked: nodes.frameAll() }
            Item { Layout.fillWidth: true }
            Text { text: "Texture size"; color: Theme.muted; font.pixelSize: Theme.body }
            DarkCombo {
                id: resCombo
                readonly property var sizes: [256, 512, 1024, 2048, 4096]
                Layout.preferredWidth: 84
                model: sizes
                currentIndex: sizes.indexOf(controller.resolution)
                onActivated: i => controller.changeResolution(sizes[i])
            }
            TextButton { primary: true; text: "Export to Godot"; onClicked: exportDialog.open() }
        }
    }

    SplitView {
        Layout.fillWidth: true
        Layout.fillHeight: true
        handle: Rectangle {
            implicitWidth: 3
            implicitHeight: 3
            color: SplitHandle.hovered || SplitHandle.pressed ? Theme.selection : Theme.line
        }
        Library {
            SplitView.preferredWidth: 170
            SplitView.minimumWidth: 120
            defs: win.catalogue
            onChosen: kind => {
                const c = nodes.viewCenter();
                // Stagger, so repeated clicks don't stack nodes exactly on top of each other.
                const off = (win.graph.nodes.length % 8) * 16;
                const id = controller.addNode(kind, c.x - 68 + off, c.y - 79 + off);
                if (id >= 0) Qt.callLater(() => nodes.select(id));
            }
        }
        NodeCanvas {
            id: nodes
            SplitView.fillWidth: true
            SplitView.minimumWidth: 300
            focus: true
            ctl: controller
            graph: win.graph
            defs: win.defsByKind
            onAddRequested: (sx, sy, wx, wy) => {
                const p = nodes.mapToItem(Overlay.overlay, sx, sy);
                addNodePopup.x = p.x;
                addNodePopup.y = Math.min(p.y, Overlay.overlay.height - addNodePopup.height - 10);
                addNodePopup.worldX = wx;
                addNodePopup.worldY = wy;
                addNodePopup.open();
            }
        }
        SplitView {
            orientation: Qt.Vertical
            SplitView.preferredWidth: 470
            SplitView.minimumWidth: 340
            handle: Rectangle {
                implicitWidth: 3
                implicitHeight: 3
                color: SplitHandle.hovered || SplitHandle.pressed ? Theme.selection : Theme.line
            }
            PreviewPanel {
                id: previewPanel
                SplitView.fillHeight: true
                SplitView.minimumHeight: 240
                ctl: controller
                hasSelection: nodes.selectedId >= 0
            }
            ParamPanel {
                id: paramPanel
                SplitView.preferredHeight: 320
                SplitView.minimumHeight: 120
                ctl: controller
                pickColor: win.pickColor
                node: win.graph.nodes.find(n => n.id === nodes.selectedId) ?? null
                def: node ? win.defsByKind[node.kind] : null
            }
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 26
        color: Theme.panel
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            Text {
                Layout.fillWidth: true
                text: controller.errorText !== "" ? controller.errorText : controller.statusText
                color: controller.errorText !== "" ? Theme.danger : Theme.muted
                font.pixelSize: Theme.small + 1
                elide: Text.ElideRight
            }
        }
    }

    }
}
