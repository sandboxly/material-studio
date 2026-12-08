import QtQuick
import QtQuick.Controls
import MaterialStudio

// The graph. A node is its texture: a large swatch with its name beneath.
// Geometry is computed from `positions` so wires and hit tests need no item lookups.
Rectangle {
    id: canvas
    required property var ctl
    property var graph: ({ nodes: [], edges: [] })
    property var defs: ({})
    property var positions: ({})
    property int selectedId: -1
    property real zoom: 1
    property real panX: 40
    property real panY: 40
    // While dragging a wire: { fromId, fromKind, toId, toPort, x, y, reverse }.
    property var pending: null
    property var hoverPort: null
    signal addRequested(real screenX, real screenY, real worldX, real worldY)

    readonly property int nodeW: 136
    readonly property int nodeH: 158
    readonly property int swatch: 120
    color: Theme.canvas
    clip: true

    onGraphChanged: {
        const p = {};
        for (const n of graph.nodes) p[n.id] = { x: n.pos[0], y: n.pos[1] };
        positions = p;
        if (selectedId >= 0 && !graph.nodes.some(n => n.id === selectedId)) selectedId = -1;
        wires.requestPaint();
    }

    function toScreen(wx, wy) { return { x: wx * zoom + panX, y: wy * zoom + panY }; }
    function toWorld(sx, sy) { return { x: (sx - panX) / zoom, y: (sy - panY) / zoom }; }
    function defOf(n) { return defs[n.kind]; }
    function inputY(i) { return 22 + i * 30; }
    function inputPos(id, port) {
        const n = graph.nodes.find(x => x.id === id);
        const i = defOf(n).inputs.findIndex(p => p.name === port);
        return { x: positions[id].x, y: positions[id].y + inputY(i) };
    }
    function outputPos(id) {
        return { x: positions[id].x + nodeW, y: positions[id].y + 8 + swatch / 2 };
    }
    function viewCenter() { return toWorld(width / 2, height / 2); }

    function frameAll() {
        if (graph.nodes.length === 0) { zoom = 1; panX = 40; panY = 40; return; }
        let a = 1e9, b = 1e9, c = -1e9, d = -1e9;
        for (const n of graph.nodes) {
            const p = positions[n.id];
            a = Math.min(a, p.x); b = Math.min(b, p.y);
            c = Math.max(c, p.x + nodeW); d = Math.max(d, p.y + nodeH);
        }
        const m = 48;
        zoom = Math.max(0.2, Math.min(1.2, Math.min((width - m * 2) / (c - a), (height - m * 2) / (d - b))));
        panX = (width - (c - a) * zoom) / 2 - a * zoom;
        panY = (height - (d - b) * zoom) / 2 - b * zoom;
    }

    // The port a wire could plug into near a screen position, or null.
    function portNear(sx, sy) {
        if (!pending) return null;
        const w = toWorld(sx, sy);
        const reach = 18 / zoom;
        let best = null, bestD = reach;
        for (const n of graph.nodes) {
            if (pending.reverse) {
                if (!defOf(n).output || n.id === pending.toId) continue;
                const o = outputPos(n.id);
                const d = Math.hypot(o.x - w.x, o.y - w.y);
                if (d < bestD) { bestD = d; best = { id: n.id, output: true, x: o.x, y: o.y }; }
            } else {
                if (n.id === pending.fromId) continue;
                for (const port of defOf(n).inputs) {
                    const o = inputPos(n.id, port.name);
                    const d = Math.hypot(o.x - w.x, o.y - w.y);
                    if (d < bestD) { bestD = d; best = { id: n.id, port: port.name, x: o.x, y: o.y }; }
                }
            }
        }
        return best;
    }

    function updateWire(sx, sy) {
        const p = pending; p.x = sx; p.y = sy; pending = p;
        hoverPort = portNear(sx, sy);
        wires.requestPaint();
    }

    function finishWire() {
        const p = pending, h = hoverPort;
        pending = null; hoverPort = null;
        if (p.reverse) {
            if (h) ctl.connectPorts(h.id, p.toId, p.toPort);
        } else if (p.detachedTo !== undefined) {
            if (!h) ctl.disconnectPort(p.detachedTo, p.detachedPort);
            else if (h.id !== p.detachedTo || h.port !== p.detachedPort)
                ctl.moveEdge(p.fromId, p.detachedTo, p.detachedPort, h.id, h.port);
        } else if (h) {
            ctl.connectPorts(p.fromId, h.id, h.port);
        }
        wires.requestPaint();
    }

    function select(id) {
        selectedId = id;
        ctl.setViewedNode(id);
        wires.requestPaint();
    }

    // Empty canvas: drag to pan, click to deselect, right-click to add, wheel to zoom.
    // A trackpad scrolls to pan and uses Ctrl-scroll or a pinch to zoom.
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        property real lastX: 0
        property real lastY: 0
        property bool moved: false
        onPressed: mouse => {
            canvas.forceActiveFocus();
            lastX = mouse.x; lastY = mouse.y; moved = false;
        }
        onPositionChanged: mouse => {
            if (Math.abs(mouse.x - lastX) + Math.abs(mouse.y - lastY) > 0) moved = true;
            canvas.panX += mouse.x - lastX;
            canvas.panY += mouse.y - lastY;
            lastX = mouse.x; lastY = mouse.y;
        }
        onReleased: mouse => {
            if (moved) return;
            if (mouse.button === Qt.RightButton) {
                const w = canvas.toWorld(mouse.x, mouse.y);
                canvas.addRequested(mouse.x, mouse.y, w.x, w.y);
            } else if (mouse.button === Qt.LeftButton) {
                canvas.select(-1);
            }
        }
        onWheel: wheel => {
            const trackpad = wheel.pixelDelta.x !== 0 || wheel.pixelDelta.y !== 0;
            if (trackpad && !(wheel.modifiers & Qt.ControlModifier)) {
                canvas.panX += wheel.pixelDelta.x;
                canvas.panY += wheel.pixelDelta.y;
            } else {
                canvas.zoomAt(wheel.x, wheel.y, Math.pow(1.0015, wheel.angleDelta.y));
            }
        }
    }
    PinchHandler {
        target: null
        property real last: 1
        onActiveChanged: last = 1
        onActiveScaleChanged: {
            canvas.zoomAt(centroid.position.x, centroid.position.y, activeScale / last);
            last = activeScale;
        }
    }
    function zoomAt(x, y, factor) {
        const before = toWorld(x, y);
        zoom = Math.max(0.2, Math.min(2.5, zoom * factor));
        panX = x - before.x * zoom;
        panY = y - before.y * zoom;
    }
    onZoomChanged: wires.requestPaint()
    onPanXChanged: wires.requestPaint()
    onPanYChanged: wires.requestPaint()

    Canvas {
        id: wires
        anchors.fill: parent
        function curve(ctx, a, b) {
            const dx = Math.max(40, Math.abs(b.x - a.x) * 0.5);
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.bezierCurveTo(a.x + dx, a.y, b.x - dx, b.y, b.x, b.y);
            ctx.stroke();
        }
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            const z = canvas.zoom;
            for (const e of canvas.graph.edges) {
                if (!canvas.positions[e.from] || !canvas.positions[e.to]) continue;
                // A wire being re-plugged follows the cursor instead.
                const p = canvas.pending;
                if (p && p.detachedTo === e.to && p.detachedPort === e.to_port) continue;
                const from = canvas.graph.nodes.find(n => n.id === e.from);
                const a = canvas.outputPos(e.from), b = canvas.inputPos(e.to, e.to_port);
                const touching = e.from === canvas.selectedId || e.to === canvas.selectedId;
                ctx.strokeStyle = touching ? Theme.selection
                    : canvas.defOf(from).output === "color" ? Theme.wireColor : Theme.wireGray;
                ctx.lineWidth = Math.max(1.2, (touching ? 2.4 : 1.8) * z);
                curve(ctx, canvas.toScreen(a.x, a.y), canvas.toScreen(b.x, b.y));
            }
            const p = canvas.pending;
            if (p) {
                ctx.strokeStyle = Theme.selection;
                ctx.lineWidth = 2;
                const cursor = { x: p.x, y: p.y };
                if (p.reverse) {
                    const b = canvas.inputPos(p.toId, p.toPort);
                    curve(ctx, cursor, canvas.toScreen(b.x, b.y));
                } else {
                    const a = canvas.outputPos(p.fromId);
                    curve(ctx, canvas.toScreen(a.x, a.y), cursor);
                }
                if (canvas.hoverPort) {
                    const s = canvas.toScreen(canvas.hoverPort.x, canvas.hoverPort.y);
                    ctx.beginPath();
                    ctx.arc(s.x, s.y, 9, 0, Math.PI * 2);
                    ctx.stroke();
                }
            }
        }
    }

    Item {
        id: world
        transform: [
            Scale { xScale: canvas.zoom; yScale: canvas.zoom },
            Translate { x: canvas.panX; y: canvas.panY }
        ]
        Repeater {
            model: canvas.graph.nodes
            delegate: Item {
                id: nodeItem
                required property var modelData
                readonly property var def: canvas.defOf(modelData)
                readonly property int nodeId: modelData.id
                readonly property bool selected: canvas.selectedId === nodeId
                readonly property string title: {
                    if (modelData.kind !== "output") return def.label;
                    const param = def.params[0];
                    const ch = modelData.params.channel;
                    return param.options[ch === undefined ? param.default : ch];
                }
                x: modelData.pos[0]
                y: modelData.pos[1]
                width: canvas.nodeW
                height: canvas.nodeH

                Rectangle {
                    anchors.fill: parent
                    radius: 2
                    color: Theme.panel
                    border.width: nodeItem.selected ? 2 : 1
                    border.color: nodeItem.selected ? Theme.selection : Theme.line
                }
                Image {
                    x: 8
                    y: 8
                    width: canvas.swatch
                    height: canvas.swatch
                    cache: false
                    smooth: true
                    source: "image://ms/thumb/" + nodeItem.nodeId + "?" + canvas.ctl.thumbRev
                }
                Text {
                    x: 8
                    y: 8 + canvas.swatch + 5
                    width: canvas.swatch
                    text: nodeItem.title
                    color: nodeItem.modelData.kind === "output" ? Theme.selection : Theme.text
                    font.pixelSize: Theme.body
                    elide: Text.ElideRight
                }
                MouseArea {
                    id: body
                    anchors.fill: parent
                    hoverEnabled: true
                    property real startX: 0
                    property real startY: 0
                    property bool moved: false
                    onPressed: mouse => {
                        canvas.forceActiveFocus();
                        canvas.select(nodeItem.nodeId);
                        startX = mouse.x; startY = mouse.y; moved = false;
                    }
                    onPositionChanged: mouse => {
                        if (!pressed) return;
                        moved = true;
                        nodeItem.x += mouse.x - startX;
                        nodeItem.y += mouse.y - startY;
                        canvas.positions[nodeItem.nodeId] = { x: nodeItem.x, y: nodeItem.y };
                        wires.requestPaint();
                    }
                    onReleased: if (moved) canvas.ctl.moveNode(nodeItem.nodeId, nodeItem.x, nodeItem.y)
                }
                // Input ports, on the left edge.
                Repeater {
                    model: nodeItem.def.inputs
                    delegate: Item {
                        id: inPort
                        required property var modelData
                        required property int index
                        x: -10
                        y: canvas.inputY(index) - 10
                        width: 20
                        height: 20
                        Rectangle {
                            anchors.centerIn: parent
                            width: 12; height: 12; radius: 6
                            color: inPort.modelData.kind === "color" ? Theme.wireColor : Theme.wireGray
                            border.width: 2
                            border.color: Theme.line
                        }
                        Text {
                            visible: body.containsMouse || inMouse.containsMouse || canvas.pending !== null
                            anchors.right: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            text: inPort.modelData.name
                            color: Theme.text
                            font.pixelSize: Theme.small
                            style: Text.Outline
                            styleColor: Theme.line
                        }
                        MouseArea {
                            id: inMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            function screen(mouse) { return mapToItem(canvas, mouse.x, mouse.y); }
                            onPressed: mouse => {
                                const s = screen(mouse);
                                const e = canvas.graph.edges.find(e => e.to === nodeItem.nodeId && e.to_port === inPort.modelData.name);
                                canvas.pending = e
                                    ? { fromId: e.from, detachedTo: e.to, detachedPort: e.to_port, x: s.x, y: s.y }
                                    : { reverse: true, toId: nodeItem.nodeId, toPort: inPort.modelData.name, x: s.x, y: s.y };
                                wires.requestPaint();
                            }
                            onPositionChanged: mouse => { if (pressed) { const s = screen(mouse); canvas.updateWire(s.x, s.y); } }
                            onReleased: canvas.finishWire()
                        }
                    }
                }
                // Output port, on the right edge.
                Item {
                    visible: nodeItem.def.output !== null
                    x: canvas.nodeW - 10
                    y: 8 + canvas.swatch / 2 - 10
                    width: 20
                    height: 20
                    Rectangle {
                        anchors.centerIn: parent
                        width: 12; height: 12; radius: 6
                        color: nodeItem.def.output === "color" ? Theme.wireColor : Theme.wireGray
                        border.width: 2
                        border.color: Theme.line
                    }
                    MouseArea {
                        anchors.fill: parent
                        function screen(mouse) { return mapToItem(canvas, mouse.x, mouse.y); }
                        onPressed: mouse => {
                            const s = screen(mouse);
                            canvas.pending = { fromId: nodeItem.nodeId, x: s.x, y: s.y };
                        }
                        onPositionChanged: mouse => { if (pressed) { const s = screen(mouse); canvas.updateWire(s.x, s.y); } }
                        onReleased: canvas.finishWire()
                    }
                }
            }
        }
    }

    Text {
        visible: canvas.graph.nodes.length === 0
        anchors.centerIn: parent
        text: "Press Tab or right-click to add your first node"
        color: Theme.muted
        font.pixelSize: Theme.title
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Delete || event.key === Qt.Key_Backspace) {
            if (selectedId >= 0) { ctl.removeNode(selectedId); select(-1); event.accepted = true; }
        } else if (event.key === Qt.Key_F) {
            frameAll(); event.accepted = true;
        } else if (event.key === Qt.Key_D) {
            if (selectedId >= 0) { const n = ctl.duplicateNode(selectedId); if (n >= 0) select(n); event.accepted = true; }
        }
    }
    Keys.onTabPressed: {
        const c = viewCenter();
        addRequested(width / 2, height / 2, c.x, c.y);
    }
}
