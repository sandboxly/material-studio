import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import MaterialStudio

// Parameters of the selected node.
Rectangle {
    id: root
    required property var ctl
    property var node: null
    property var def: null
    // Generic color picker provided by the window: pick(rgba array, callback(rgba array)).
    property var pickColor: null
    color: Theme.panel

    function valueOf(p) {
        // Bindings can re-run while the panel is being torn down after a delete.
        if (!node) return p.default;
        const v = node.params[p.name];
        return v === undefined ? p.default : v;
    }
    function commit(p, v) {
        node.params[p.name] = v;
        ctl.setParam(node.id, p.name, JSON.stringify(v));
    }

    Text {
        visible: !root.node
        anchors.centerIn: parent
        width: parent.width - 40
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: "Select a node to edit it"
        color: Theme.muted
        font.pixelSize: Theme.body
    }

    ScrollView {
        visible: !!root.node
        anchors.fill: parent
        contentWidth: availableWidth
        ColumnLayout {
            width: parent.width
            spacing: 10
            Text {
                Layout.fillWidth: true
                Layout.topMargin: 10
                Layout.leftMargin: 12
                text: root.def ? root.def.label : ""
                color: Theme.text
                font.pixelSize: Theme.title
                font.weight: Font.DemiBold
            }
            Text {
                visible: !!root.def && root.def.params.length === 0
                Layout.leftMargin: 12
                text: "This node has no settings"
                color: Theme.muted
                font.pixelSize: Theme.body
            }
            Repeater {
                model: root.def ? root.def.params : []
                delegate: ColumnLayout {
                    id: row
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    spacing: 3
                    Text {
                        text: row.modelData.label
                        color: Theme.muted
                        font.pixelSize: Theme.small + 1
                    }
                    Loader {
                        Layout.fillWidth: true
                        sourceComponent: ({ float: numberEditor, int: numberEditor, bool: boolEditor,
                                            color: colorEditor, enum: enumEditor, gradient: gradientEditor, text: textEditor })[row.modelData.type]
                        property var param: row.modelData
                    }
                }
            }
            Item { Layout.preferredHeight: 8 }
        }
    }

    Component {
        id: numberEditor
        RowLayout {
            spacing: 8
            readonly property var p: param
            readonly property bool isInt: p.type === "int"
            function fmt(v) { return isInt ? String(Math.round(v)) : Number(v).toFixed(3); }
            Slider {
                id: slider
                objectName: "slider_" + p.name
                Layout.fillWidth: true
                implicitHeight: 22
                from: p.min
                to: p.max
                stepSize: isInt ? 1 : 0
                snapMode: isInt ? Slider.SnapAlways : Slider.NoSnap
                value: root.valueOf(p)
                onMoved: { const v = isInt ? Math.round(value) : value; root.commit(p, v); box.text = fmt(v); }
                onPressedChanged: if (!pressed) root.ctl.endEdit()
                background: Rectangle {
                    x: slider.leftPadding
                    y: slider.topPadding + slider.availableHeight / 2 - height / 2
                    width: slider.availableWidth
                    height: 4
                    radius: 2
                    color: Theme.line
                    Rectangle {
                        width: slider.visualPosition * parent.width
                        height: parent.height
                        radius: 2
                        color: Theme.muted
                    }
                }
                handle: Rectangle {
                    x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
                    y: slider.topPadding + slider.availableHeight / 2 - height / 2
                    width: 12; height: 12; radius: 6
                    color: slider.pressed ? Theme.selection : Theme.text
                    border.width: slider.visualFocus ? 2 : 0
                    border.color: Theme.selection
                }
            }
            TextField {
                id: box
                Layout.preferredWidth: 58
                implicitHeight: 24
                text: fmt(root.valueOf(p))
                color: Theme.text
                font.pixelSize: Theme.small + 1
                horizontalAlignment: TextInput.AlignRight
                padding: 3
                background: Rectangle { color: Theme.raised; radius: 2 }
                onEditingFinished: {
                    const parsed = parseFloat(text);
                    if (isNaN(parsed)) { text = fmt(root.valueOf(p)); return; }
                    const c = Math.max(p.min, Math.min(p.max, isInt ? Math.round(parsed) : parsed));
                    text = fmt(c);
                    slider.value = c;
                    root.commit(p, c);
                    root.ctl.endEdit();
                }
            }
        }
    }
    // A file path (the image input's). Committed when editing finishes, not per keystroke:
    // every commit re-reads the file.
    Component {
        id: textEditor
        TextField {
            readonly property var p: param
            implicitHeight: 24
            text: root.valueOf(p)
            color: Theme.text
            font.pixelSize: Theme.small + 1
            padding: 3
            selectByMouse: true
            background: Rectangle { color: Theme.raised; radius: 2 }
            onEditingFinished: if (text !== root.valueOf(p)) { root.commit(p, text); root.ctl.endEdit(); }
        }
    }
    Component {
        id: boolEditor
        CheckBox {
            readonly property var p: param
            checked: root.valueOf(p)
            onToggled: { root.commit(p, checked); root.ctl.endEdit(); }
        }
    }
    Component {
        id: enumEditor
        DarkCombo {
            readonly property var p: param
            model: p.options
            currentIndex: root.valueOf(p)
            onActivated: index => { root.commit(p, index); root.ctl.endEdit(); }
        }
    }
    Component {
        id: colorEditor
        Rectangle {
            readonly property var p: param
            property var rgba: root.valueOf(p)
            implicitHeight: 28
            radius: 2
            color: Qt.rgba(rgba[0], rgba[1], rgba[2], 1)
            border.color: Theme.line
            MouseArea {
                anchors.fill: parent
                onClicked: root.pickColor(parent.rgba, c => {
                    parent.rgba = c;
                    root.commit(parent.p, c);
                    root.ctl.endEdit();
                })
            }
        }
    }
    Component {
        id: gradientEditor
        GradientEditor {
            readonly property var p: param
            stops: root.valueOf(p)
            onEdited: next => { stops = next; root.commit(p, next); }
            onEditFinished: root.ctl.endEdit()
            onPickColor: index => {
                const s = stops[index];
                root.pickColor([s.color[0], s.color[1], s.color[2], 1], c => {
                    const next = stops.slice();
                    next[index] = { pos: s.pos, color: [c[0], c[1], c[2]] };
                    stops = next;
                    root.commit(p, next);
                    root.ctl.endEdit();
                });
            }
        }
    }
}
