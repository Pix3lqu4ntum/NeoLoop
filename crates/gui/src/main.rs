// Throwaway spike (It. 6): three draggable cards linked by paths, pan and zoom.

slint::slint! {
    #[edition = "1.19"]
    // Positions are in model units, scaled by `zoom` on screen.
    component Card inherits Rectangle {
        in property <float> zoom;
        in property <string> title;
        in-out property <float> model-x;
        in-out property <float> model-y;

        x: model-x * zoom * 1px;
        y: model-y * zoom * 1px;
        width: 160px * zoom;
        height: 90px * zoom;
        background: touch.pressed ? #dbe7ff : white;
        border-color: #33415c;
        border-width: 1px;
        border-radius: 8px * zoom;

        Text {
            text: root.title;
            color: #1b2435;
            font-size: 16px * root.zoom;
        }

        touch := TouchArea {
            mouse-cursor: self.pressed ? grabbing : grab;
            moved => {
                root.model-x += (self.mouse-x - self.pressed-x) / 1px / root.zoom;
                root.model-y += (self.mouse-y - self.pressed-y) / 1px / root.zoom;
            }
        }
    }

    component Link inherits Path {
        in property <float> zoom;
        in property <float> from-x;
        in property <float> from-y;
        in property <float> to-x;
        in property <float> to-y;

        // One path unit per logical pixel.
        viewbox-width: self.width / 1px;
        viewbox-height: self.height / 1px;
        stroke: #33415c;
        stroke-width: 2px;

        MoveTo { x: (root.from-x + 80) * root.zoom; y: (root.from-y + 45) * root.zoom; }
        LineTo { x: (root.to-x + 80) * root.zoom; y: (root.to-y + 45) * root.zoom; }
    }

    export component Spike inherits Window {
        title: "NeoLoop - Slint spike";
        preferred-width: 1000px;
        preferred-height: 700px;
        background: #f4f5f7;

        property <float> zoom: 1;

        view := Flickable {
            // Dragging belongs to the cards. Wheel and trackpad still pan.
            mouse-drag-pan-enabled: false;
            content-width: 2000px * root.zoom;
            content-height: 1500px * root.zoom;

            TouchArea {
                scroll-event(event) => {
                    // Control is Cmd on macOS.
                    if (!event.modifiers.control || event.delta-y == 0px) {
                        return reject;
                    }
                    let next = clamp(root.zoom * (event.delta-y > 0px ? 1.05 : 1 / 1.05), 0.25, 4);
                    let factor = next / root.zoom;
                    // Keep the point under the pointer still.
                    view.content-x -= self.mouse-x * (factor - 1);
                    view.content-y -= self.mouse-y * (factor - 1);
                    root.zoom = next;
                    return accept;
                }
            }

            Link { width: view.content-width; height: view.content-height; zoom: root.zoom; from-x: a.model-x; from-y: a.model-y; to-x: b.model-x; to-y: b.model-y; }
            Link { width: view.content-width; height: view.content-height; zoom: root.zoom; from-x: b.model-x; from-y: b.model-y; to-x: c.model-x; to-y: c.model-y; }

            a := Card { zoom: root.zoom; title: "Client"; model-x: 80; model-y: 120; }
            b := Card { zoom: root.zoom; title: "Order"; model-x: 420; model-y: 280; }
            c := Card { zoom: root.zoom; title: "Product"; model-x: 720; model-y: 120; }
        }

        Text {
            x: 12px;
            y: parent.height - 28px;
            color: #5b6475;
            text: "Drag a card. Scroll to pan, Cmd/Ctrl + scroll to zoom (" + round(root.zoom * 100) + " %).";
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    Spike::new()?.run()
}
