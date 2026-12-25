// The on-screen keyboard for a controller, without its looks (PadKeys.qml draws it): which key is selected, which letters show.
import QtQuick

QtObject {
    id: k
    property string enter: "Enter"        // the name of the last key
    property bool layers: true            // capitals and symbols (a password); without: letters and digits (a search)
    property int layer: 0                 // 0 small letters, 1 capitals, 2 symbols
    property int x: 0
    property int y: 1
    signal typed(string text)
    signal erased()
    signal entered()

    readonly property var small: [["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"], ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
        ["a", "s", "d", "f", "g", "h", "j", "k", "l", "'"], ["z", "x", "c", "v", "b", "n", "m", "-", "&", "."]]
    readonly property var symbols: [["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"], ["!", "@", "#", "$", "%", "^", "&", "*", "(", ")"],
        ["-", "_", "=", "+", "[", "]", "{", "}", "\\", "|"], [";", ":", "'", "\"", ",", ".", "<", ">", "/", "?"], ["`", "~", "€", "£", "§", "°", "é", "è", "ç", "à"]]
    readonly property var rows: (layer === 2 ? symbols : layer === 1 ? small.map(r => r.map(c => c.toUpperCase())) : small)
        .concat([layers ? [layer === 1 ? "abc" : "ABC", layer === 2 ? "abc" : "#+=", "Space", "Delete", enter] : ["Space", "Delete", enter]])
    readonly property int col: Math.min(x, rows[Math.min(y, rows.length - 1)].length - 1)

    // false when the edge is reached upwards or downwards (the caller may leave the keyboard there)
    function move(dx, dy) {
        const row = rows[y];
        if (dx !== 0) { x = Math.max(0, Math.min(row.length - 1, col + dx)); return true; }
        const to = y + dy;
        if (to < 0 || to >= rows.length) return false;
        // keep the place on the keyboard when the rows have a different number of keys
        x = Math.round((col + 0.5) / row.length * rows[to].length - 0.5);
        y = to;
        return true;
    }
    function press() {
        const c = rows[y][col];
        if (c === enter) entered();
        else if (c === "Delete") erased();
        else if (c === "Space") typed(" ");
        else if (c === "ABC") layer = 1;
        else if (c === "#+=") { layer = 2; y = rows.length - 1; }
        else if (c === "abc") { layer = 0; y = rows.length - 1; }
        else { typed(c); if (layer === 1) layer = 0; }
    }
    function reset() { layer = 0; x = 0; y = 1; }
}
