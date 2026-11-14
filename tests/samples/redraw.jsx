// Redraws every type layer of the active document with Photoshop's own engine: each layer's
// anti-aliasing is switched to another setting and back, which keeps the setting but makes
// Photoshop render the type again. Run with File > Scripts > Browse, then save the document.

var other = function (method) {
    return method === AntiAlias.SHARP ? AntiAlias.CRISP : AntiAlias.SHARP;
};

var redraw = function (layers) {
    for (var i = 0; i < layers.length; i++) {
        var layer = layers[i];
        if (layer.typename === "LayerSet") {
            redraw(layer.layers);
        } else if (layer.kind === LayerKind.TEXT) {
            var text = layer.textItem;
            var method = text.antiAliasMethod;
            text.antiAliasMethod = other(method);
            text.antiAliasMethod = method;
        }
    }
};

redraw(app.activeDocument.layers);
