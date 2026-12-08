import QtQuick
import QtQuick.Controls
import MaterialStudio

// Ramp for the Gradient Map node. Click the bar to add a stop, drag a stop to move it,
// double-click a stop to change its color, right-click to remove it.
Item {
    id: root
    property var stops: []
    signal edited(var stops)
    signal editFinished()
    signal pickColor(int index)
    implicitHeight: 44

    function sorted() { return stops.slice().sort((a, b) => a.pos - b.pos); }
    function css(c) { return Qt.rgba(c[0], c[1], c[2], 1); }
    function colorAt(t) {
        const s = sorted();
        if (t <= s[0].pos) return s[0].color;
        for (let i = 1; i < s.length; i++) {
            if (t <= s[i].pos) {
                const k = (t - s[i - 1].pos) / Math.max(s[i].pos - s[i - 1].pos, 0.0001);
                return [0, 1, 2].map(c => s[i - 1].color[c] * (1 - k) + s[i].color[c] * k);
            }
        }
        return s[s.length - 1].color;
    }
    onStopsChanged: bar.requestPaint()

    Canvas {
        id: bar
        width: parent.width
        height: 24
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            const g = ctx.createLinearGradient(0, 0, width, 0);
            for (const s of root.sorted()) g.addColorStop(Math.max(0, Math.min(1, s.pos)), root.css(s.color));
            ctx.fillStyle = g;
            ctx.fillRect(0, 0, width, height);
        }
        MouseArea {
            anchors.fill: parent
            onClicked: mouse => {
                if (root.stops.length >= 8) return;
                const t = mouse.x / width;
                root.edited(root.stops.concat([{ pos: t, color: root.colorAt(t) }]));
                root.editFinished();
            }
        }
    }
    Repeater {
        model: root.stops
        delegate: Rectangle {
            id: handle
            required property var modelData
            required property int index
            x: modelData.pos * (root.width) - width / 2
            y: 20
            width: 14
            height: 20
            radius: 2
            color: root.css(modelData.color)
            border.width: 2
            border.color: Theme.text
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onPositionChanged: mouse => {
                    if (!pressed || !(pressedButtons & Qt.LeftButton)) return;
                    const p = mapToItem(root, mouse.x, mouse.y);
                    const next = root.stops.slice();
                    next[handle.index] = { pos: Math.max(0, Math.min(1, p.x / root.width)), color: handle.modelData.color };
                    root.edited(next);
                }
                onReleased: root.editFinished()
                onDoubleClicked: root.pickColor(handle.index)
                onClicked: mouse => {
                    if (mouse.button === Qt.RightButton && root.stops.length > 1) {
                        const next = root.stops.slice();
                        next.splice(handle.index, 1);
                        root.edited(next);
                        root.editFinished();
                    }
                }
            }
        }
    }
}
