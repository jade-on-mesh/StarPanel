// StarScreen touchscreens: forwards the VerseGuide module's values to the StarScreen bridge on this
// PC, which shows them on StarScreen's ESP32 touchscreens (the MSN page's VerseGuide card).
//
// What it reads: only values published by VerseMFD's VerseGuide module (plugins.verseguide.*), and of
// those only the location, directions, heading guide, sun and connection.
// Where they go: ws://127.0.0.1:<port> on this PC, nowhere else. It keeps nothing.
// It runs no game actions and presses no keys.

var PREFIX = "plugins.verseguide.";
// Only what the panels show: your location, directions, the heading guide, the sun, and whether
// VerseGuide Desktop is connected. Not the overlays or VerseGuide's events.
var GROUPS = ["spot", "route", "guide", "sun", "link"];

function wanted(rest) {
  for (var i = 0; i < GROUPS.length; i++) {
    var g = GROUPS[i], c = rest.charAt(g.length);
    if (rest.indexOf(g) === 0 && (c === "." || c === "_" || c === "/")) return true;
  }
  return false;
}
var ws = null;          // the WebSocket id while open
var connecting = false;
var retryAt = 0;        // tick count for the next try
var ticks = 0;
var paths = [];         // the VerseGuide values we follow
var pending = {};       // changes not yet sent
var dirty = false;
var full = {};          // everything we know, sent again after a reconnect
var shown = "";         // the status line now

function port() {
  var s = vmfd.settings || {};
  var p = s.port ? Math.round(s.port) : 2955;
  return p >= 1024 && p <= 65535 ? p : 2955;
}

function findPaths() {
  // The VerseGuide module's values, from the value catalog (no names hard-coded here).
  var list = vmfd.api.values() || [];
  var out = [];
  for (var i = 0; i < list.length; i++) {
    var v = list[i];
    if (v && typeof v.path === "string" && v.path.indexOf(PREFIX) === 0 && wanted(v.path.slice(PREFIX.length))) out.push(v.path);
  }
  out.sort();
  return out;
}

function follow() {
  var found = findPaths();
  if (found.join(",") === paths.join(",")) return;
  paths = found;
  if (paths.length) vmfd.subscribe(paths, 10);
  vmfd.log("following " + paths.length + " VerseGuide values");
}

function connect() {
  if (ws !== null || connecting) return;
  connecting = true;
  ws = vmfd.ws.open("ws://127.0.0.1:" + port());
  if (ws === null) {
    connecting = false;
    shown = "";
    vmfd.status("Can't open the bridge's address", { error: true });
    retryAt = ticks + 50;
  }
}

function status(text) {
  if (text !== shown) { shown = text; vmfd.status(text); }
}

// What the status line says while connected: whether VerseGuide's values are coming in.
function liveStatus() {
  var n = 0;
  for (var k in full) if (full[k] !== null && full[k] !== undefined && full[k] !== "") n++;
  if (!paths.length) return "Connected; waiting for the VerseGuide module";
  if (!n) return "Connected; no VerseGuide values yet (is VerseGuide Desktop running?)";
  return "Sending VerseGuide to StarScreen";
}

function send(msg) {
  if (ws !== null) vmfd.ws.send(ws, JSON.stringify(msg));
}

vmfd.onWs(function (e) {
  if (e.id !== ws) return;
  if (e.type === "open") {
    connecting = false;
    send({ t: "hello", app: "VerseMFD module starscreen", version: "1.0.1" });
    send({ t: "vg", snapshot: true, values: full });
    status(liveStatus());
  } else if (e.type === "message") {
    // The bridge only says welcome; nothing it sends is acted on.
  } else if (e.type === "close") {
    ws = null;
    connecting = false;
    status("StarScreen isn't listening: in StarScreen's Options, turn on VerseGuide through VerseMFD and click Save");
    retryAt = ticks + 30;
  }
});

vmfd.onState(function (changes) {
  for (var p in changes) {
    if (p.indexOf(PREFIX) !== 0) continue;
    var k = p.substring(PREFIX.length);
    pending[k] = changes[p];
    full[k] = changes[p];
    dirty = true;
  }
});

vmfd.onTick(function () {
  ticks++;
  if (ticks % 50 === 1) follow();             // every 5 s: the VerseGuide module may start later
  if (ws === null && !connecting && ticks >= retryAt) connect();
  if (dirty && ws !== null && !connecting) {
    send({ t: "vg", values: pending });
    pending = {};
    dirty = false;
  }
  if (ws !== null && !connecting && ticks % 10 === 0) status(liveStatus());
});

vmfd.onSettings(function () {
  // A new port: reconnect there.
  if (ws !== null) vmfd.ws.close(ws);
  ws = null;
  connecting = false;
  retryAt = 0;
});

vmfd.onShutdown(function () {
  if (ws !== null) vmfd.ws.close(ws);
});

vmfd.status("Starting");
follow();
connect();
