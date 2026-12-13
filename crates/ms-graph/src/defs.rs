//! Static catalogue of node types: ports, parameters and defaults.
//!
//! A node's WGSL shader lives in `ms-engine`, keyed by `NodeDef::kind`. The order of
//! `params` defines how values are packed into the shader's uniform block.

/// What a port carries. Grayscale textures store `(v, v, v, 1)`; connecting a color
/// output to a grayscale input converts through luminance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortKind {
    Gray,
    Color,
}

#[derive(Clone, Copy, Debug)]
pub struct PortDef {
    pub name: &'static str,
    pub kind: PortKind,
    /// Value sampled when the input is unconnected (applied to rgb).
    pub default: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum ParamKind {
    Float { min: f32, max: f32, default: f32 },
    Int { min: i32, max: i32, default: i32 },
    Bool { default: bool },
    Color { default: [f32; 4] },
    Enum { options: &'static [&'static str], default: u32 },
    Gradient,
    /// A line of text, e.g. a file path. Never packed into the shader's uniform block: the
    /// engine reads it on the CPU (the image input's file).
    Text { default: &'static str },
}

#[derive(Clone, Copy, Debug)]
pub struct ParamDef {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
}

#[derive(Clone, Copy, Debug)]
pub struct NodeDef {
    pub kind: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub inputs: &'static [PortDef],
    /// Kind of the single output; `None` for material output nodes.
    pub output: Option<PortKind>,
    pub params: &'static [ParamDef],
    /// Passes of the shader; later passes read the previous pass as `in0`.
    pub passes: u32,
}

/// PBR channels a material output node can write.
///
/// A saved document stores an output node's channel as its INDEX in [`CHANNELS`], so the
/// table is append-only: a new channel goes at the end, never between, or every saved
/// document would quietly retarget its outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    BaseColor,
    Normal,
    Roughness,
    Metallic,
    AmbientOcclusion,
    Height,
    Emission,
    Opacity,
    /// Light passing through the material (2026-12-08, for the game's beeswax candle). A
    /// COLOUR map: the hue is the colour light takes on its way through, the brightness how
    /// much gets through (white-ish = thin and translucent, a wax rim or a leaf; black =
    /// opaque). Unconnected means no subsurface at all, so older materials are unchanged.
    Subsurface,
}

/// One channel's facts, in one place: everything else asks this table.
pub struct ChannelInfo {
    pub channel: Channel,
    /// Stable identifier, also the suffix of exported file names (`<name>_<id>.png`).
    pub id: &'static str,
    pub label: &'static str,
    /// Colour maps keep RGB; the rest are gray (a colour input converts through luminance).
    pub color: bool,
}

const fn ch(channel: Channel, id: &'static str, label: &'static str, color: bool) -> ChannelInfo {
    ChannelInfo { channel, id, label, color }
}

/// Append-only (see [`Channel`]).
pub const CHANNELS: [ChannelInfo; 9] = [
    ch(Channel::BaseColor, "albedo", "Base Color", true),
    ch(Channel::Normal, "normal", "Normal", true),
    ch(Channel::Roughness, "roughness", "Roughness", false),
    ch(Channel::Metallic, "metallic", "Metallic", false),
    ch(Channel::AmbientOcclusion, "ao", "Ambient Occlusion", false),
    ch(Channel::Height, "height", "Height", false),
    ch(Channel::Emission, "emission", "Emission", true),
    ch(Channel::Opacity, "opacity", "Opacity", false),
    ch(Channel::Subsurface, "subsurface", "Subsurface", true),
];

impl Channel {
    pub const ALL: [Channel; CHANNELS.len()] = {
        let mut out = [Channel::BaseColor; CHANNELS.len()];
        let mut i = 0;
        while i < CHANNELS.len() {
            out[i] = CHANNELS[i].channel;
            i += 1;
        }
        out
    };
    /// Every channel's id, in table order (the MCP tools' enum).
    pub const IDS: [&'static str; CHANNELS.len()] = {
        let mut out = [""; CHANNELS.len()];
        let mut i = 0;
        while i < CHANNELS.len() {
            out[i] = CHANNELS[i].id;
            i += 1;
        }
        out
    };

    fn info(self) -> &'static ChannelInfo {
        &CHANNELS[self as usize]
    }

    /// Stable identifier, also used for exported file names.
    pub fn id(self) -> &'static str {
        self.info().id
    }

    pub fn label(self) -> &'static str {
        self.info().label
    }

    /// Whether the map keeps its colour (otherwise it is gray).
    pub fn is_color(self) -> bool {
        self.info().color
    }

    pub fn from_index(i: u32) -> Option<Channel> {
        Self::ALL.get(i as usize).copied()
    }
}

/// The output node's channel picker: labels in table order, so the stored index is the row.
const CHANNEL_NAMES: [&str; CHANNELS.len()] = {
    let mut out = [""; CHANNELS.len()];
    let mut i = 0;
    while i < CHANNELS.len() {
        out[i] = CHANNELS[i].label;
        i += 1;
    }
    out
};

const fn port(name: &'static str, kind: PortKind, default: f32) -> PortDef {
    PortDef { name, kind, default }
}
const fn float(name: &'static str, label: &'static str, min: f32, max: f32, default: f32) -> ParamDef {
    ParamDef { name, label, kind: ParamKind::Float { min, max, default } }
}
const fn int(name: &'static str, label: &'static str, min: i32, max: i32, default: i32) -> ParamDef {
    ParamDef { name, label, kind: ParamKind::Int { min, max, default } }
}
const fn color(name: &'static str, label: &'static str, default: [f32; 4]) -> ParamDef {
    ParamDef { name, label, kind: ParamKind::Color { default } }
}
const fn text(name: &'static str, label: &'static str, default: &'static str) -> ParamDef {
    ParamDef { name, label, kind: ParamKind::Text { default } }
}
const fn choice(name: &'static str, label: &'static str, options: &'static [&'static str], default: u32) -> ParamDef {
    ParamDef { name, label, kind: ParamKind::Enum { options, default } }
}

use PortKind::{Color as C, Gray as G};

static DEFS: &[NodeDef] = &[
    // ---- Inputs ----
    // A PNG from disk (2026-12-02, for composing a model's own texture set from maps baked off
    // its mesh: ambient occlusion, curvature, position, material ID, per-part coordinates).
    // A relative path is read from the graph file's folder, `~/` from home. 8- and 16-bit PNGs;
    // the values are used as stored (no colour-space change), resampled to the graph's size.
    // An empty path is black; a file that cannot be read stops the evaluation with its reason.
    NodeDef { kind: "image", label: "Image Input", category: "Inputs", inputs: &[], output: Some(C), passes: 1,
        params: &[
            text("path", "File (PNG)", ""),
            choice("channel", "Channel", &["RGBA", "Red", "Green", "Blue", "Alpha"], 0),
            // Nearest for data that must not blend between texels: IDs, wrapped coordinates.
            choice("filter", "Filter", &["Bilinear", "Nearest"], 0),
        ] },
    // ---- Generators ----
    NodeDef { kind: "uniform_color", label: "Uniform Color", category: "Generators", inputs: &[], output: Some(C), passes: 1,
        params: &[color("color", "Color", [0.5, 0.5, 0.5, 1.0])] },
    NodeDef { kind: "uniform_gray", label: "Uniform Gray", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[float("value", "Value", 0.0, 1.0, 0.5)] },
    NodeDef { kind: "perlin", label: "Perlin Noise", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("scale", "Scale", 1, 64, 4),
            int("octaves", "Octaves", 1, 10, 5),
            float("persistence", "Persistence", 0.0, 1.0, 0.5),
            int("seed", "Seed", 0, 9999, 0),
            // Multiplies the vertical frequency, so features run along X: wood grain, fibres,
            // brushed metal. Last, so files saved before it existed keep their packing.
            int("stretch", "Stretch X", 1, 32, 1),
        ] },
    NodeDef { kind: "voronoi", label: "Voronoi", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("scale", "Scale", 1, 64, 6),
            float("jitter", "Jitter", 0.0, 1.0, 1.0),
            choice("mode", "Mode", &["Distance", "Edges", "Cell ID"], 0),
            int("seed", "Seed", 0, 9999, 0),
        ] },
    NodeDef { kind: "checker", label: "Checker", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[int("tiles", "Tiles", 1, 64, 4)] },
    NodeDef { kind: "bricks", label: "Bricks", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("columns", "Columns", 1, 32, 4),
            int("rows", "Rows", 1, 64, 8),
            float("offset", "Row Offset", 0.0, 1.0, 0.5),
            float("gap", "Gap", 0.0, 0.5, 0.05),
            float("bevel", "Bevel", 0.0, 0.5, 0.05),
            float("variation", "Height Variation", 0.0, 1.0, 0.2),
            int("seed", "Seed", 0, 9999, 0),
        ] },
    NodeDef { kind: "gradient", label: "Linear Gradient", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            choice("axis", "Axis", &["Horizontal", "Vertical"], 1),
            ParamDef { name: "mirror", label: "Mirror (tiles)", kind: ParamKind::Bool { default: true } },
        ] },
    NodeDef { kind: "shape", label: "Shape", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            choice("shape", "Shape", &["Disc", "Square", "Hemisphere"], 0),
            float("size", "Size", 0.0, 1.0, 0.5),
            float("softness", "Softness", 0.0, 1.0, 0.02),
        ] },
    // Wood on a board's face, U along the grain: rings that close into cathedral arches, knots
    // the rings flow round, drying checks. "Relief" is weathered: the latewood stands proud.
    NodeDef { kind: "wood_grain", label: "Wood Grain", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("rings", "Rings across", 2, 128, 24),
            float("figure", "Figure (arches)", 0.0, 1.0, 0.5),
            float("wavy", "Waviness", 0.0, 1.0, 0.3),
            float("late", "Latewood share", 0.05, 0.9, 0.3),
            int("knots", "Knots", 0, 16, 2),
            float("knot_size", "Knot size", 0.0, 0.2, 0.03),
            float("fibre", "Fibre", 0.0, 1.0, 0.5),
            choice("mode", "Output", &["Relief", "Latewood", "Knots", "Checks", "Ring phase"], 0),
            int("seed", "Seed", 0, 9999, 0),
            float("checks", "Checks", 0.0, 1.0, 0.3),
            // The tile's world length along U over its length across V (2026-12-02, Langsommar's
            // house boards: one tile is 2.4 m of board along by 0.6 m across, aspect 4). Knots
            // and checks are drawn round in the WORLD, so in the texture they shrink along U.
            float("aspect", "Aspect (U length / V length)", 0.25, 8.0, 1.0),
        ] },
    // Overlapping courses of slates or shingles, ridge at the top. Gaps and cut corners show
    // the course below; height is a sawtooth that rises to each tile's tail.
    NodeDef { kind: "shingles", label: "Shingles", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("columns", "Tiles across", 1, 32, 8),
            int("rows", "Courses", 2, 64, 12),
            float("offset", "Course offset", 0.0, 1.0, 0.5),
            choice("shape", "Tail shape", &["Square", "Round", "Pointed", "Clipped"], 0),
            float("gap", "Gap", 0.0, 0.3, 0.03),
            float("thickness", "Thickness", 0.0, 1.0, 0.6),
            float("jitter", "Jitter", 0.0, 1.0, 0.3),
            choice("mode", "Output", &["Height", "Random per tile", "Tile mask", "Along tile"], 0),
            int("seed", "Seed", 0, 9999, 0),
            float("wear", "Edge wear", 0.0, 1.0, 0.3),
            float("bevel", "Bevel (rows)", 0.0, 0.5, 0.04),
        ] },
    // Scattered lumps: soil crumbs, pebbles, grit, twigs. Overlaps keep the highest surface;
    // the density input (a noise, say) clumps them. Sizes are in cells.
    NodeDef { kind: "scatter", label: "Scatter", category: "Generators", output: Some(G), passes: 1,
        inputs: &[port("density", G, 1.0)],
        params: &[
            int("scale", "Cells across", 1, 128, 16),
            int("layers", "Per cell", 1, 8, 2),
            float("density", "Density", 0.0, 1.0, 1.0),
            float("size_min", "Size min (cells)", 0.02, 3.0, 0.3),
            float("size_max", "Size max (cells)", 0.02, 3.0, 0.7),
            float("aspect", "Elongation", 1.0, 16.0, 1.0),
            float("spin", "Rotation", 0.0, 1.0, 1.0),
            float("lump", "Lumpiness", 0.0, 1.0, 0.4),
            float("profile", "Profile (flat..peaked)", 0.0, 1.0, 0.3),
            float("height_var", "Height variation", 0.0, 1.0, 0.5),
            choice("mode", "Output", &["Height", "Random per instance", "Mask", "Edge"], 0),
            int("seed", "Seed", 0, 9999, 0),
            float("aspect_min", "Elongation min", 1.0, 16.0, 1.0),
        ] },
    // Crack networks: crazed clay and mud (Voronoi borders, some cells split again by finer
    // cracks) or charcoal's blocky checking (wandering long cracks, slanted cross cracks).
    // Width is an even distance to the border; Height rounds the blocks' edges off.
    NodeDef { kind: "cracks", label: "Cracks", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("scale", "Cells across", 1, 64, 8),
            int("stretch", "Stretch X", 1, 8, 1),
            choice("style", "Style", &["Crazed", "Blocky"], 0),
            float("jitter", "Jitter", 0.0, 1.0, 0.8),
            float("width", "Width (cells)", 0.0, 0.3, 0.04),
            float("width_var", "Width variation", 0.0, 1.0, 0.5),
            float("ragged", "Raggedness", 0.0, 1.0, 0.4),
            float("breakup", "Breakup", 0.0, 1.0, 0.4),
            float("rounding", "Edge rounding (cells)", 0.0, 1.0, 0.1),
            choice("mode", "Output", &["Height", "Crack mask", "Cell ID", "Distance"], 0),
            int("seed", "Seed", 0, 9999, 0),
            float("slant", "Slant (blocky)", 0.0, 1.0, 0.3),
        ] },
    // Separate, convex, rounded stones with gaps between them (fieldstone, cobbles, pebbles;
    // inverted at a low density, dents and chips), domed faces, a smaller layer of chinking
    // stones in the gaps.
    NodeDef { kind: "stones", label: "Stones", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("scale", "Cells across", 1, 64, 8),
            int("stretch", "Stretch X", 1, 4, 1),
            float("size", "Size (cells)", 0.1, 1.6, 0.95),
            float("size_var", "Size variation", 0.0, 1.0, 0.35),
            float("squareness", "Squareness", 0.0, 1.0, 0.3),
            float("lumpiness", "Lumpiness", 0.0, 2.0, 0.8),
            float("tilt", "Tilt (radians)", 0.0, 1.6, 0.25),
            float("dome", "Dome", 0.0, 1.0, 0.5),
            float("density", "Density", 0.0, 1.0, 1.0),
            float("chinks", "Chinking stones", 0.0, 1.0, 0.5),
            float("jitter", "Jitter", 0.0, 1.0, 0.6),
            choice("mode", "Output", &["Height", "Stone mask", "Stone ID", "Distance"], 0),
            int("seed", "Seed", 0, 9999, 0),
            float("elongation", "Elongation", 0.0, 1.0, 0.0),
            // Packed: a laid wall. Each stone fills the room its neighbours leave (a weighted
            // Voronoi, rounded), less an even joint; Size variation is the weights' spread.
            choice("packing", "Packing", &["Scattered", "Packed"], 0),
            float("joint", "Joint width (cells, packed)", 0.0, 0.4, 0.08),
        ] },
    // Knapped stone (flint, chert, obsidian; 2026-12-02): every cell a conchoidal FLAKE SCAR,
    // a shallow bowl deepest by its point of percussion, with ripple rings round that point and
    // hackle lines running out from it. The surface is the lowest of the bowls, so neighbouring
    // scars meet in sharp ridges (arrises), as they do on a knapped face. Size variation lets a
    // few scars take more room than their cell.
    NodeDef { kind: "flake_scars", label: "Flake Scars", category: "Generators", inputs: &[], output: Some(G), passes: 1,
        params: &[
            int("scale", "Cells across", 1, 64, 6),
            float("jitter", "Jitter", 0.0, 1.0, 0.8),
            float("size_var", "Size variation", 0.0, 1.0, 0.4),
            float("depth", "Depth", 0.0, 1.0, 0.5),
            float("ripples", "Ripples", 0.0, 1.0, 0.3),
            float("ripple_count", "Ripple rings (per cell)", 1.0, 40.0, 9.0),
            float("hackles", "Hackles", 0.0, 1.0, 0.2),
            float("ridge_width", "Ridge width (mask)", 0.001, 0.3, 0.04),
            choice("mode", "Output", &["Height", "Scar ID", "Ridge mask", "Ripples"], 0),
            int("seed", "Seed", 0, 9999, 0),
        ] },
    // ---- Filters ----
    NodeDef { kind: "invert", label: "Invert", category: "Filters", output: Some(C), passes: 1, params: &[],
        inputs: &[port("input", C, 0.0)] },
    // Repeats the input value as a sawtooth: growth rings from a height field, contour lines.
    NodeDef { kind: "bands", label: "Bands", category: "Filters", output: Some(G), passes: 1,
        inputs: &[port("input", G, 0.0)],
        params: &[
            float("count", "Count", 1.0, 200.0, 10.0),
            float("offset", "Offset", 0.0, 1.0, 0.0),
        ] },
    NodeDef { kind: "levels", label: "Levels", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0)],
        params: &[
            float("in_low", "Input Low", 0.0, 1.0, 0.0),
            float("in_high", "Input High", 0.0, 1.0, 1.0),
            float("gamma", "Gamma", 0.1, 5.0, 1.0),
            float("out_low", "Output Low", 0.0, 1.0, 0.0),
            float("out_high", "Output High", 0.0, 1.0, 1.0),
        ] },
    NodeDef { kind: "blend", label: "Blend", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("foreground", C, 0.0), port("background", C, 0.0), port("mask", G, 1.0)],
        params: &[
            choice("mode", "Mode", &["Copy", "Add", "Subtract", "Multiply", "Screen", "Overlay", "Min", "Max"], 0),
            float("opacity", "Opacity", 0.0, 1.0, 1.0),
        ] },
    NodeDef { kind: "blur", label: "Blur", category: "Filters", output: Some(C), passes: 2,
        inputs: &[port("input", C, 0.0)],
        params: &[float("radius", "Radius (% of width)", 0.0, 10.0, 1.0)] },
    NodeDef { kind: "warp", label: "Warp", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0), port("warp", G, 0.5)],
        params: &[float("intensity", "Intensity", 0.0, 1.0, 0.1)] },
    NodeDef { kind: "transform", label: "Transform", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0)],
        params: &[
            int("tile_x", "Tile X", 1, 32, 1),
            int("tile_y", "Tile Y", 1, 32, 1),
            int("rotate", "Rotate (90° steps)", 0, 3, 0),
            float("offset_x", "Offset X", 0.0, 1.0, 0.0),
            float("offset_y", "Offset Y", 0.0, 1.0, 0.0),
        ] },
    // Samples the input at coordinates read from a map (2026-12-02): R across the input, G down
    // it, both 0..1 and wrapping, scaled by the tiles. With a coordinate map baked off a mesh
    // (each part's own along/around), a tiling texture follows the part: grain along a haft,
    // a twist round a cord. The coordinate map is read per texel, never blended.
    NodeDef { kind: "uv_remap", label: "UV Remap", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0), port("coords", C, 0.0)],
        params: &[
            int("tile_x", "Tiles X", 1, 64, 1),
            int("tile_y", "Tiles Y", 1, 64, 1),
            float("offset_x", "Offset X", 0.0, 1.0, 0.0),
            float("offset_y", "Offset Y", 0.0, 1.0, 0.0),
        ] },
    NodeDef { kind: "gradient_map", label: "Gradient Map", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", G, 0.0)],
        params: &[ParamDef { name: "ramp", label: "Ramp", kind: ParamKind::Gradient }] },
    NodeDef { kind: "hsl", label: "HSL", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0)],
        params: &[
            float("hue", "Hue Shift", -0.5, 0.5, 0.0),
            float("saturation", "Saturation", 0.0, 2.0, 1.0),
            float("lightness", "Lightness", 0.0, 2.0, 1.0),
        ] },
    // Packs three gray maps into one image's channels (2026-11-13, for a game shader that reads
    // several data maps out of one texture: the smelter's embers, heat in R and a per-block phase
    // in G). Unconnected channels are 0; alpha is 1.
    NodeDef { kind: "combine", label: "Combine Channels", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("red", G, 0.0), port("green", G, 0.0), port("blue", G, 0.0)], params: &[] },
    NodeDef { kind: "normal_from_height", label: "Normal from Height", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("height", G, 0.5)],
        params: &[
            float("strength", "Strength", 0.0, 32.0, 4.0),
            // A texel's world length along X over its length along Y (2026-12-02): a tile laid
            // stretched (aspect 4: 2.4 m by 0.6 m) has its X slopes that much gentler.
            float("aspect", "Aspect (X length / Y length)", 0.25, 8.0, 1.0),
        ] },
    // Lays one tangent-space normal map over another (2026-12-13, Langsommar LANG-7): `base` a
    // high-to-low bake (the round-overs, the joints), `detail` the material's own (a grain's
    // normal_from_height). Reoriented normal mapping (Barre-Brisebois and Hill 2012): the detail is
    // ROTATED onto the base's normal, not added, so a scallop on a rounded edge keeps both. A base
    // texel that unpacks with z <= 0 (black or gray: a gap the bake never reached) takes the detail
    // alone; a detail texel with z <= 0 counts as flat. `strength` scales the detail's tilt.
    NodeDef { kind: "normal_blend", label: "Normal Blend", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("base", C, 0.5), port("detail", C, 0.5), port("mask", G, 1.0)],
        params: &[float("strength", "Detail Strength", 0.0, 2.0, 1.0)] },
    NodeDef { kind: "ao_from_height", label: "AO from Height", category: "Filters", output: Some(G), passes: 1,
        inputs: &[port("height", G, 0.5)],
        params: &[
            float("radius", "Radius (% of width)", 0.1, 10.0, 2.0),
            float("strength", "Strength", 0.0, 8.0, 1.5),
        ] },
    NodeDef { kind: "curvature", label: "Curvature", category: "Filters", output: Some(G), passes: 1,
        inputs: &[port("height", G, 0.5)],
        params: &[
            float("radius", "Radius (% of width)", 0.05, 5.0, 0.3),
            float("strength", "Strength", 0.0, 32.0, 4.0),
        ] },
    NodeDef { kind: "directional_blur", label: "Directional Blur", category: "Filters", output: Some(C), passes: 1,
        inputs: &[port("input", C, 0.0)],
        params: &[
            float("angle", "Angle (deg)", 0.0, 180.0, 0.0),
            float("length", "Length (% of width)", 0.0, 50.0, 5.0),
        ] },
    // ---- Output ----
    // `channel` is an index into `CHANNELS` (append-only). Subsurface is a colour map: hue =
    // the colour light takes through the material, brightness = how much gets through.
    NodeDef { kind: "output", label: "Material Output", category: "Output", output: None, passes: 1,
        inputs: &[port("input", C, 0.0)],
        params: &[choice("channel", "Channel", &CHANNEL_NAMES, 0)] },
];

pub fn all_defs() -> &'static [NodeDef] {
    DEFS
}

pub fn def(kind: &str) -> Option<&'static NodeDef> {
    DEFS.iter().find(|d| d.kind == kind)
}
