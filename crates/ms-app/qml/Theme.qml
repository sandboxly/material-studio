pragma Singleton
import QtQuick

// Neutral on purpose: a tinted surround would skew how people judge the colors of a material.
// Color appears only where it carries meaning.
QtObject {
    readonly property color canvas: "#3c3c3c"
    readonly property color panel: "#303030"
    readonly property color raised: "#4a4a4a"
    readonly property color hover: "#565656"
    readonly property color line: "#262626"
    readonly property color text: "#e8e8e8"
    readonly property color muted: "#ababab"
    readonly property color selection: "#f0b93a"
    readonly property color wireGray: "#c9c9c9"
    readonly property color wireColor: "#6fb4e8"
    readonly property color danger: "#ff8f80"
    readonly property int small: 11
    readonly property int body: 13
    readonly property int title: 15
}
