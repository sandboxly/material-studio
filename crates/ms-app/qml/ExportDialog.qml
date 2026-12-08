import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import MaterialStudio

Dialog {
    id: dlg
    required property var ctl
    title: "Export"
    // 0: Langsommar's map set, 1: a Godot StandardMaterial3D.
    property int target: 0
    readonly property bool game: target === 0
    modal: true
    width: 460
    anchors.centerIn: Overlay.overlay
    property bool confirmOverwrite: false
    background: Rectangle { color: Theme.panel; border.color: Theme.line; radius: 3 }
    header: Text {
        padding: 14
        text: dlg.title
        color: Theme.text
        font.pixelSize: Theme.title
        font.weight: Font.DemiBold
    }
    onOpened: { confirmOverwrite = false; if (nameField.text === "") nameField.text = ctl.documentName.replace(/\.msgraph$/, "").replace(/[^A-Za-z0-9_-]/g, "_"); }

    FolderDialog {
        id: folder
        title: "Choose the folder that contains project.godot"
        onAccepted: dlg.ctl.chooseExportProject(selectedFolder)
    }
    FolderDialog {
        id: gameFolder
        title: "Choose the folder for the set, e.g. game/assets/<thing>/materials"
        onAccepted: dlg.ctl.chooseLangsommarFolder(selectedFolder)
    }

    component Field: TextField {
        Layout.fillWidth: true
        color: Theme.text
        font.pixelSize: Theme.body
        background: Rectangle { color: Theme.raised; radius: 3 }
    }
    component Label2: Text {
        color: Theme.muted
        font.pixelSize: Theme.small + 1
    }

    contentItem: ColumnLayout {
        spacing: 6
        Segmented {
            objectName: "exportTarget"
            options: ["Langsommar", "Godot"]
            current: dlg.target
            onPicked: i => { dlg.target = i; dlg.confirmOverwrite = false; }
        }
        Label2 { visible: dlg.game; Layout.topMargin: 6; text: "Folder (the game reads <name>_albedo.png, _normal, _roughness, _metallic, _ao, _subsurface)"; wrapMode: Text.WordWrap; Layout.fillWidth: true }
        RowLayout {
            visible: dlg.game
            Field { readOnly: true; text: dlg.ctl.langsommarFolder; placeholderText: "No folder chosen"; placeholderTextColor: Theme.muted }
            TextButton { text: "Choose"; onClicked: gameFolder.open() }
        }
        Label2 { visible: !dlg.game; Layout.topMargin: 6; text: "Godot project" }
        RowLayout {
            visible: !dlg.game
            Field { readOnly: true; text: dlg.ctl.exportProject; placeholderText: "No project chosen"; placeholderTextColor: Theme.muted }
            TextButton { text: "Choose"; onClicked: folder.open() }
        }
        Label2 { visible: !dlg.game; text: "Folder inside the project"; Layout.topMargin: 6 }
        Field { id: subField; visible: !dlg.game; text: dlg.ctl.exportSubfolder; onTextEdited: dlg.confirmOverwrite = false }
        Label2 { text: dlg.game ? "Set name" : "Material name"; Layout.topMargin: 6 }
        Field { id: nameField; onTextEdited: dlg.confirmOverwrite = false }
        Text {
            visible: dlg.confirmOverwrite
            Layout.fillWidth: true
            Layout.topMargin: 6
            wrapMode: Text.WordWrap
            text: nameField.text + " already exists in this folder. Export again to replace it and its textures."
            color: Theme.selection
            font.pixelSize: Theme.body
        }
        Text {
            visible: dlg.ctl.errorText !== ""
            Layout.fillWidth: true
            Layout.topMargin: 6
            wrapMode: Text.WordWrap
            text: dlg.ctl.errorText
            color: Theme.danger
            font.pixelSize: Theme.body
        }
        Text {
            visible: dlg.ctl.lastExport !== ""
            Layout.fillWidth: true
            Layout.topMargin: 6
            wrapMode: Text.WordWrap
            text: dlg.ctl.lastExport
            color: Theme.text
            font.pixelSize: Theme.body
        }
    }
    footer: RowLayout {
        spacing: 8
        Item { Layout.fillWidth: true }
        TextButton { text: "Close"; onClicked: dlg.close(); Layout.bottomMargin: 12 }
        TextButton {
            Layout.rightMargin: 12
            Layout.bottomMargin: 12
            primary: true
            text: "Export"
            enabled: (dlg.game ? dlg.ctl.langsommarFolder : dlg.ctl.exportProject) !== "" && nameField.text !== ""
            onClicked: {
                const exists = dlg.game ? dlg.ctl.langsommarWouldOverwrite(nameField.text)
                                        : dlg.ctl.exportWouldOverwrite(subField.text, nameField.text);
                if (!dlg.confirmOverwrite && exists) {
                    dlg.confirmOverwrite = true;
                    return;
                }
                dlg.confirmOverwrite = false;
                if (dlg.game)
                    dlg.ctl.exportLangsommar(nameField.text);
                else
                    dlg.ctl.exportMaterial(subField.text, nameField.text);
            }
        }
    }
}
