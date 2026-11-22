import { landBands } from "../portfolio-v1/land.js";

// An illustrative atlas. The points and routes are artwork, independent of live peer data.
const canvas = document.querySelector(".scope canvas");
const ctx = canvas.getContext("2d");
const rad = Math.PI / 180;
let longitude = 8;
let seconds = 0;
const landColors = Array.from(
  { length: 32 },
  (_, i) => `rgba(179,219,175,${0.46 + (0.49 * i) / 31})`,
);
const tilt = 23 * rad;
const surface = [];
function location(lat, lon) {
  lat *= rad;
  lon *= rad;
  return [
    Math.cos(lat) * Math.sin(lon),
    Math.sin(lat),
    Math.cos(lat) * Math.cos(lon),
  ];
}
for (const [latitude, count, ...ranges] of landBands) {
  for (let pair = 0; pair < ranges.length; pair += 2) {
    for (let i = ranges[pair]; i <= ranges[pair + 1]; i++) {
      surface.push(location(latitude, -180 + (360 * i) / count));
    }
  }
}

const hubs = [
  [40, -74],
  [52, 1],
  [6, 3],
  [-23, -46],
  [-1, 37],
  [19, 72],
  [31, 31],
  [52, 71],
  [35, 139],
  [60, -110],
].map((p) => location(...p));
const links = [
  [0, 1],
  [0, 3],
  [0, 9],
  [1, 2],
  [1, 5],
  [1, 6],
  [1, 7],
  [2, 3],
  [2, 4],
  [4, 5],
  [5, 7],
  [7, 8],
];
function route(a, b) {
  const angle = Math.acos(a.reduce((sum, val, i) => sum + val * b[i], 0));
  return Array.from({ length: 61 }, (_, i) => {
    const t = i / 60;
    const bulge = 1 + 0.17 * Math.sin(Math.PI * t);
    return a.map(
      (v, j) =>
        (bulge * (Math.sin((1 - t) * angle) * v + Math.sin(t * angle) * b[j])) /
        Math.sin(angle),
    );
  });
}
const routes = links.map(([a, b]) => route(hubs[a], hubs[b]));
const meridians = Array.from({ length: 12 }, (_, i) =>
  Array.from({ length: 91 }, (_, j) => location(j * 2 - 90, i * 30)),
);
const parallels = Array.from({ length: 7 }, (_, i) =>
  Array.from({ length: 181 }, (_, j) => location(i * 25 - 75, j * 2)),
);
function draw() {
  const box = canvas.getBoundingClientRect();
  if (!box.width || !ctx) return;
  const scale = Math.min(devicePixelRatio || 1, 2);
  const w = box.width,
    h = box.height;
  const width = Math.round(w * scale);
  const height = Math.round(h * scale);
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const r = Math.min(w * 0.35, h * 0.414),
    cx = w * 0.5,
    cy = h * 0.505;
  const yaw = longitude * rad,
    co = Math.cos(yaw),
    si = Math.sin(yaw);
  function project([x, y, z]) {
    const depth = x * si + z * co;
    return [
      cx + r * (x * co - z * si),
      cy - r * (y * Math.cos(tilt) - depth * Math.sin(tilt)),
      y * Math.sin(tilt) + depth * Math.cos(tilt),
    ];
  }
  function path(points, color, width, raised = false) {
    ctx.beginPath();
    let active = false;
    for (const point of points) {
      const [x, y, z] = project(point);
      if (z < 0 && (!raised || Math.hypot(x - cx, y - cy) < r)) {
        active = false;
        continue;
      }
      if (active) ctx.lineTo(x, y);
      else ctx.moveTo(x, y);
      active = true;
    }
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.stroke();
  }
  function circle(x, y, radius, color, fill = false) {
    ctx.beginPath();
    ctx.arc(x, y, radius, 0, 2 * Math.PI);
    if (fill) {
      ctx.fillStyle = color;
      ctx.fill();
    } else {
      ctx.strokeStyle = color;
      ctx.lineWidth = 1;
      ctx.stroke();
    }
  }
  // The calibrated outer ring gives the globe a visible frame as it rotates.
  const rim = r * 1.13;
  circle(cx, cy, rim, "#647d684f");
  for (let i = 0; i < 120; i++) {
    const angle = (i * Math.PI) / 60,
      len = i % 10 === 0 ? 6 : 2.2;
    ctx.beginPath();
    ctx.moveTo(cx + rim * Math.cos(angle), cy + rim * Math.sin(angle));
    ctx.lineTo(
      cx + (rim + len) * Math.cos(angle),
      cy + (rim + len) * Math.sin(angle),
    );
    ctx.strokeStyle = i % 10 === 0 ? "#98ab92" : "#55695a";
    ctx.stroke();
  }
  const shade = ctx.createRadialGradient(
    cx - r * 0.38,
    cy - r * 0.42,
    0,
    cx,
    cy,
    r,
  );
  shade.addColorStop(0, "#315141");
  shade.addColorStop(0.75, "#213b2e");
  shade.addColorStop(1, "#16271e");
  circle(cx, cy, r, shade, true);
  for (const line of [...meridians, ...parallels]) path(line, "#65826e66", 0.7);
  const dot = Math.max(0.7, r * 0.0063);
  for (const point of surface) {
    const [x, y, z] = project(point);
    if (z <= 0) continue;
    const size = dot * (0.42 + 0.58 * z);
    ctx.fillStyle = landColors[Math.min(31, Math.floor(32 * z))];
    ctx.fillRect(x - size, y - size, size * 2, size * 2);
  }
  circle(cx, cy, r, "#9ebaa15c");
  for (const [index, line] of routes.entries()) {
    path(line, "#ff9d69", Math.max(1, r * 0.006), true);
    const phase = (seconds / 3.6 + index * 0.37) % 1;
    const offset = phase * (line.length - 1);
    const segment = Math.floor(offset);
    const fraction = offset - segment;
    const point = line[segment].map(
      (value, axis) => value + (line[segment + 1][axis] - value) * fraction,
    );
    const [x, y, z] = project(point);
    if (z >= 0 || Math.hypot(x - cx, y - cy) >= r) {
      circle(x, y, Math.max(2, r * 0.014), "#ffae6b55", true);
      circle(x, y, Math.max(1.4, r * 0.008), "#fff2cd", true);
    }
  }
  for (const [index, hub] of hubs.entries()) {
    const [x, y, z] = project(hub);
    if (z <= 0) continue;
    const pulse = (seconds / 2.8 + index * 0.31) % 1;
    circle(
      x,
      y,
      r * (0.018 + 0.048 * pulse),
      `rgba(255,166,108,${0.85 * (1 - pulse)})`,
    );
    circle(x, y, Math.max(2.3, r * 0.015), "#ffb17a", true);
  }
  for (const [x, y] of [
    [6, 7],
    [w - 6, 7],
    [6, h - 7],
    [w - 6, h - 7],
  ]) {
    ctx.strokeStyle = "#829989";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x - 4, y);
    ctx.lineTo(x + 4, y);
    ctx.moveTo(x, y - 4);
    ctx.lineTo(x, y + 4);
    ctx.stroke();
  }
}
if (ctx) {
  draw();
  document.querySelector(".still").hidden = true;
  new ResizeObserver(draw).observe(canvas.parentElement);
  const motionButton = document.getElementById("globe-motion");
  const preference = matchMedia("(prefers-reduced-motion: reduce)");
  let playing = !preference.matches;
  let visible = false;
  let start;
  let frame = 0;
  let previous;
  function animate(now) {
    frame = requestAnimationFrame(animate);
    if (previous === undefined) previous = now;
    const elapsed = now - previous;
    if (elapsed < 1000 / 24) return;
    previous = now;
    const delta = Math.min(elapsed, 150) / 1000;
    longitude = (longitude + delta * 5) % 360;
    seconds += delta;
    draw();
  }
  function updatePlayback() {
    cancelAnimationFrame(frame);
    previous = undefined;
    motionButton.textContent = playing ? "Pause animation" : "Play animation";
    if (playing && visible && !document.hidden && !start)
      frame = requestAnimationFrame(animate);
  }
  motionButton.hidden = false;
  motionButton.addEventListener("click", () => {
    playing = !playing;
    updatePlayback();
  });
  preference.addEventListener("change", () => {
    playing = !preference.matches;
    updatePlayback();
  });
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    updatePlayback();
  }).observe(canvas);
  document.addEventListener("visibilitychange", updatePlayback);
  canvas.tabIndex = 0;
  canvas.setAttribute(
    "aria-label",
    "Illustration of peer connections on a globe. Use the left and right arrow keys to rotate.",
  );
  canvas.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    longitude += event.key === "ArrowLeft" ? -10 : 10;
    draw();
  });
  canvas.addEventListener("pointerdown", (event) => {
    start = { x: event.clientX, angle: longitude };
    updatePlayback();
    canvas.setPointerCapture(event.pointerId);
  });
  let scheduled = false;
  canvas.addEventListener("pointermove", (event) => {
    if (!start) return;
    longitude = start.angle - (event.clientX - start.x) * 0.5;
    if (!scheduled) {
      scheduled = true;
      requestAnimationFrame(() => {
        scheduled = false;
        draw();
      });
    }
  });
  canvas.addEventListener("lostpointercapture", () => {
    start = undefined;
    updatePlayback();
  });
}
