// Frame player for animated documentation examples (research R6).
//
// Each `.fairyflow-player` holds pre-rendered frames of a scene's segments. The
// player follows the editor's playback: Next plays to the next cue, Back plays
// the segment back in reverse, and Back again jumps to the segment's start.
// Without scripts, the still pictures at each cue stay visible instead.
(function () {
  "use strict";

  function setup(root) {
    if (root.dataset.ready) return;
    root.dataset.ready = "1";
    const data = JSON.parse(root.dataset.player);
    const segments = data.segments;
    const interval = 1000 / data.fps;
    const url = (file) => data.base + file;

    const view = document.createElement("div");
    view.className = "fairyflow-player-view";
    const img = document.createElement("img");
    img.width = data.width;
    img.height = data.height;
    img.alt = "Animated slide";
    const bar = document.createElement("div");
    bar.className = "fairyflow-player-bar";
    const button = (label, title) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.title = title;
      b.setAttribute("aria-label", title);
      bar.appendChild(b);
      return b;
    };
    const back = button("⏮", "Back");
    const play = button("▶", "Play");
    const next = button("⏭", "Next");
    const label = document.createElement("span");
    label.className = "fairyflow-player-label";
    bar.appendChild(label);
    view.append(img, bar);
    root.prepend(view);
    root.classList.add("fairyflow-player-ready");

    let segment = 0;
    let frame = 0;
    let timer = null;
    let reversed = false; // true during and right after reverse playback
    let loaded = false;

    function show() {
      img.src = url(segments[segment].frames[frame]);
      const last = frame === segments[segment].frames.length - 1;
      label.textContent = last ? segments[segment].label : `Segment ${segment + 1}`;
    }

    function preload() {
      if (loaded) return;
      loaded = true;
      for (const s of segments) for (const f of s.frames) new Image().src = url(f);
    }

    function stop() {
      if (timer !== null) clearInterval(timer);
      timer = null;
      play.textContent = "▶";
      play.title = "Play";
    }

    function run(step, onEnd) {
      stop();
      preload();
      timer = setInterval(() => {
        const count = segments[segment].frames.length;
        const target = frame + step;
        if (target < 0 || target >= count) {
          stop();
          if (onEnd) onEnd();
          return;
        }
        frame = target;
        show();
      }, interval);
    }

    function atEnd() {
      return frame === segments[segment].frames.length - 1;
    }

    next.addEventListener("click", () => {
      reversed = false;
      if (atEnd()) {
        if (segment === segments.length - 1) return;
        segment += 1;
        frame = 0;
        show();
      }
      run(1);
    });

    back.addEventListener("click", () => {
      if (reversed) {
        stop();
        frame = 0;
        reversed = false;
        show();
        return;
      }
      if (frame === 0) {
        if (segment === 0) return;
        segment -= 1;
        frame = segments[segment].frames.length - 1;
      }
      reversed = true;
      run(-1);
    });

    play.addEventListener("click", () => {
      if (timer !== null) {
        stop();
        return;
      }
      reversed = false;
      if (atEnd() && segment === segments.length - 1) {
        segment = 0;
        frame = 0;
        show();
      }
      const onward = () => {
        if (segment === segments.length - 1) return;
        segment += 1;
        frame = 0;
        show();
        run(1, onward);
        play.textContent = "⏸";
        play.title = "Pause";
      };
      run(1, onward);
      play.textContent = "⏸";
      play.title = "Pause";
    });

    show();
  }

  function setupAll() {
    document.querySelectorAll(".fairyflow-player").forEach(setup);
  }

  // Zensical swaps pages without reloading, and announces each page on document$.
  if (typeof document$ !== "undefined") {
    document$.subscribe(setupAll);
  } else if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", setupAll);
  } else {
    setupAll();
  }
})();
