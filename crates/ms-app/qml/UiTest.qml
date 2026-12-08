import QtQuick
import MaterialStudio

// End-to-end UI test, run with MS_UITEST=1 (see tests/ui.rs). Sends real mouse and key events
// to the window and checks the resulting graph in Rust. Exits 0 only if every step passes.
Item {
    id: t
    required property var window
    required property var ctl
    required property var canvas
    required property var shell
    required property var preview
    required property var params
    required property var addPopup

    property var steps: []
    property int index: -1
    property real deadline: 0
    property string shots: ""
    property var nodeA: -1
    property var nodeB: -1
    property var startPos: null
    property var saved: null
    property int rev0: 0

    function graph() { return JSON.parse(ctl.currentGraphJson()); }
    function node(id) { return graph().nodes.find(n => n.id === id); }
    function edge(to, port) { return graph().edges.find(e => e.to === to && e.to_port === port); }
    function fail(msg) { console.log("UITEST FAIL: " + msg); Qt.exit(1); }
    function step(name, action, until) { steps.push({ name: name, action: action, until: until || (() => true) }); }

    // World coordinates to window coordinates.
    function scene(wx, wy) {
        const s = canvas.toScreen(wx, wy);
        return canvas.mapToItem(null, s.x, s.y);
    }
    function drag(a, b) {
        ctl.testMouse(0, a.x, a.y, 1);
        ctl.testMouse(1, a.x, a.y, 1);
        const n = 6;
        for (let i = 1; i <= n; i++) ctl.testMouse(0, a.x + (b.x - a.x) * i / n, a.y + (b.y - a.y) * i / n, 1);
        ctl.testMouse(2, b.x, b.y, 1);
    }
    function click(p) { drag(p, p); }
    function nodeCenter(id) {
        const p = canvas.positions[id];
        return scene(p.x + canvas.nodeW / 2, p.y + 60);
    }
    function outPort(id) { const o = canvas.outputPos(id); return scene(o.x, o.y); }
    function inPort(id, port) { const o = canvas.inputPos(id, port); return scene(o.x, o.y); }
    function findNamed(item, name) {
        if (item.objectName === name) return item;
        for (const c of item.children) {
            const r = findNamed(c, name);
            if (r) return r;
        }
        return null;
    }
    function assert(cond, msg) { if (!cond) throw new Error(msg); }
    function shot(name) {
        if (shots !== "") shell.grabToImage(r => r.saveToFile(shots + "/" + name + ".png"));
    }

    Timer {
        id: runner
        interval: 40
        repeat: true
        onTriggered: {
            const now = Date.now();
            if (t.index >= 0) {
                const s = t.steps[t.index];
                let done = false;
                try { done = s.until(); } catch (e) { t.fail(s.name + ": " + e.message); return; }
                if (!done) {
                    if (now > t.deadline) t.fail(s.name + ": timed out; error text: " + t.ctl.errorText);
                    return;
                }
                console.log("UITEST ok: " + s.name);
            }
            t.index++;
            if (t.index >= t.steps.length) {
                console.log("UITEST PASS");
                Qt.exit(0);
                return;
            }
            t.deadline = now + 45000;
            try { t.steps[t.index].action(); } catch (e) { t.fail(t.steps[t.index].name + ": " + e.message); }
        }
    }

    Component.onCompleted: {
        try { build(); } catch (e) { fail("setup: " + e.message); return; }
        runner.start();
    }

    function build() {
        shots = ctl.testEnv("MS_UITEST_DIR");
        step("first evaluation shows thumbnails", () => { window.raise(); window.requestActivate(); },
             () => ctl.thumbRev > 0 && canvas.graph.nodes.length > 0);
        step("preview shows a frame from the game's renderer", () => {}, () => ctl.previewState === "running" && ctl.previewRev > 0
             && ctl.previewMessage.indexOf("Langsommar") === 0);
        step("frame all fits every node inside the canvas", () => canvas.frameAll(), () => {
            for (const n of canvas.graph.nodes) {
                const a = canvas.toScreen(canvas.positions[n.id].x, canvas.positions[n.id].y);
                const b = canvas.toScreen(canvas.positions[n.id].x + canvas.nodeW, canvas.positions[n.id].y + canvas.nodeH);
                assert(a.x >= 0 && a.y >= 0 && b.x <= canvas.width && b.y <= canvas.height, "node " + n.id + " is off canvas");
            }
            return true;
        });
        step("clicking a node selects it", () => {
            const n = canvas.graph.nodes[0];
            nodeA = n.id;
            click(nodeCenter(n.id));
        }, () => canvas.selectedId === nodeA);
        step("dragging a node moves it and is undoable", () => {
            startPos = node(nodeA).pos.slice();
            const c = nodeCenter(nodeA);
            drag(c, { x: c.x, y: c.y + 40 });
        }, () => {
            const moved = node(nodeA).pos;
            assert(moved[1] > startPos[1] + 5, "node did not move: " + moved);
            assert(ctl.canUndo && ctl.dirty, "move not recorded");
            return true;
        });
        step("undo restores the position", () => ctl.undo(), () => {
            assert(node(nodeA).pos[1] === startPos[1], "position not restored");
            return canvas.positions[nodeA].y === startPos[1];
        });
        step("dragging output to input creates a wire", () => {
            canvas.zoom = 1;
            canvas.panX = 40; canvas.panY = 40;
            nodeA = ctl.addNode("perlin", 500, 700);
            nodeB = ctl.addNode("invert", 700, 700);
        }, () => canvas.graph.nodes.some(n => n.id === nodeB) && canvas.positions[nodeB] !== undefined);
        step("wire appears in the graph", () => {
            canvas.panX = 40 - 400; canvas.panY = 40 - 600;
            drag(outPort(nodeA), inPort(nodeB, "input"));
        }, () => edge(nodeB, "input") !== undefined && edge(nodeB, "input").from === nodeA);
        step("dropping a wire on a node with no inputs changes nothing", () => {
            drag(outPort(nodeB), inPort(nodeA, "input"));
        }, () => {
            return edge(nodeA, "input") === undefined;
        });
        step("add a second invert node", () => {
            const c = ctl.addNode("invert", 900, 700);
            nodeA = c;
        }, () => canvas.positions[nodeA] !== undefined);
        step("wire invert to invert", () => drag(outPort(nodeB), inPort(nodeA, "input")),
             () => edge(nodeA, "input") !== undefined);
        step("wiring back makes a cycle error", () => drag(outPort(nodeA), inPort(nodeB, "input")), () => {
            assert(edge(nodeB, "input").from !== nodeA, "cycle was accepted");
            return ctl.errorText.indexOf("loop") >= 0;
        });
        step("pulling a wire off an input disconnects it", () => {
            const p = inPort(nodeA, "input");
            drag(p, { x: p.x + 90, y: p.y + 180 });
        }, () => edge(nodeA, "input") === undefined);
        step("undo reconnects it", () => ctl.undo(), () => edge(nodeA, "input") !== undefined);
        step("dragging the wire to another port moves it in one undo step", () => {
            nodeB = ctl.addNode("levels", 900, 900);
        }, () => canvas.positions[nodeB] !== undefined);
        step("wire moved", () => {
            startPos = edge(nodeA, "input").from;
            drag(inPort(nodeA, "input"), inPort(nodeB, "input"));
        }, () => edge(nodeA, "input") === undefined && edge(nodeB, "input") !== undefined && edge(nodeB, "input").from === startPos);
        step("undo restores the original wire", () => ctl.undo(),
             () => edge(nodeA, "input") !== undefined && edge(nodeB, "input") === undefined);
        step("selecting the levels node shows its parameters", () => click(nodeCenter(nodeB)), () => {
            return canvas.selectedId === nodeB && findNamed(params, "slider_gamma") !== null;
        });
        step("dragging a slider changes the parameter", () => {
            rev0 = ctl.thumbRev;
            const s = findNamed(params, "slider_gamma");
            const a = s.mapToItem(null, s.leftPadding + s.visualPosition * s.availableWidth, s.height / 2);
            drag(a, { x: a.x + 70, y: a.y });
        }, () => {
            const v = node(nodeB).params.gamma;
            assert(v !== undefined && v > 1.2, "gamma is " + v);
            return ctl.thumbRev > rev0;
        });
        step("one undo reverts the whole slider drag", () => ctl.undo(),
             () => node(nodeB).params.gamma === undefined);
        step("delete key removes the selected node", () => {
            click(nodeCenter(nodeB));
            canvas.forceActiveFocus();
            ctl.testKey(Qt.Key_Delete);
        }, () => node(nodeB) === undefined);
        step("undo brings it back", () => ctl.undo(), () => node(nodeB) !== undefined);
        step("Tab opens node search", () => {
            canvas.forceActiveFocus();
            ctl.testKey(Qt.Key_Tab);
        }, () => addPopup.opened);
        step("Escape closes node search", () => ctl.testKey(Qt.Key_Escape), () => !addPopup.visible);

        // Every environment, the backlit one included, through the panel's own control path.
        const envs = ["studio", "outdoor", "sunset", "neutral", "backlit"];
        for (const e of envs) {
            step("environment " + e, () => { rev0 = ctl.previewRev; ctl.setEnvironment(e); }, () => {
                return ctl.previewEnvironment === e && ctl.previewState === "running" && ctl.previewRev > rev0 + 2;
            });
            step("settle " + e, () => { rev0 = Date.now(); }, () => Date.now() > rev0 + 400);
            step("screenshot " + e, () => { canvas.frameAll(); shot("preview_" + e); });
        }
        step("orbit redraws", () => { rev0 = ctl.previewRev; ctl.orbit(40, 10); }, () => ctl.previewRev > rev0);

        // The remaining panels, with a real selection, for review by eye.
        step("select the gradient map", () => {
            canvas.frameAll();
            const n = canvas.graph.nodes.find(n => n.kind === "gradient_map");
            nodeB = n.id;
            click(nodeCenter(n.id));
        }, () => canvas.selectedId === nodeB && ctl.errorText === "");
        step("2D view shows the selected node", () => {
            rev0 = ctl.viewRev;
            preview.mode = 1;
        }, () => ctl.viewRev >= rev0);
        step("settle 2D", () => { rev0 = Date.now(); }, () => Date.now() > rev0 + 500);
        step("screenshot 2D", () => shot("view_2d"));
        step("settle 2D grab", () => { rev0 = Date.now(); }, () => Date.now() > rev0 + 300);
        step("show tiled", () => { preview.tile = true; rev0 = Date.now(); }, () => Date.now() > rev0 + 300);
        step("screenshot tiled", () => shot("view_tiled"));
        step("settle tiled grab", () => { preview.mode = 0; preview.tile = false; rev0 = Date.now(); }, () => Date.now() > rev0 + 300);

        // Saving and reopening must restore the same graph.
        const dir = ctl.testEnv("MS_UITEST_DIR");
        if (dir !== "") {
            const dirUrl = ctl.testEnv("MS_UITEST_DIR_URL");
            const url = dirUrl + "/saved.msgraph";
            step("save", () => {
                saved = ctl.currentGraphJson();
                assert(ctl.saveAs(url), "save failed: " + ctl.errorText);
            }, () => !ctl.dirty);
            step("new document discards it", () => ctl.newDocument(), () => ctl.currentGraphJson() !== saved);
            step("open restores it", () => ctl.openFile(url), () => {
                assert(ctl.errorText === "", ctl.errorText);
                return ctl.currentGraphJson() === saved && !ctl.dirty && !ctl.canUndo;
            });
            // Export through the same path as the dialog, into a real project folder.
            step("export", () => {
                ctl.chooseExportProject(ctl.testEnv("MS_UITEST_PROJECT_URL"));
                assert(!ctl.exportWouldOverwrite("mats", "ui_test"), "unexpected existing file");
                ctl.exportMaterial("mats", "ui_test");
            }, () => {
                assert(ctl.errorText === "", ctl.errorText);
                return ctl.lastExport.indexOf("res://mats/ui_test.tres") >= 0;
            });
            step("overwrite is detected", () => {}, () => ctl.exportWouldOverwrite("mats", "ui_test"));
            step("export the game's set", () => {
                ctl.chooseLangsommarFolder(dirUrl + "/game_set");
                assert(!ctl.langsommarWouldOverwrite("ui_test"), "unexpected existing set");
                ctl.exportLangsommar("ui_test");
            }, () => {
                assert(ctl.errorText === "", ctl.errorText);
                return ctl.lastExport.indexOf("Langsommar set") >= 0;
            });
            step("the game's set exists", () => {}, () => ctl.langsommarWouldOverwrite("ui_test"));
            step("a corrupt file reports an error and keeps the document", () => {
                saved = ctl.currentGraphJson();
                ctl.openFile(dirUrl + "/corrupt.msgraph");
            }, () => ctl.errorText.indexOf("Could not open") === 0 && ctl.currentGraphJson() === saved);
        }
    }
}
