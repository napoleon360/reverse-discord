"use strict";
(() => {
  const LIMIT = 65536;
  const HOST_LIMIT = 262144;
  const INIT_LIMIT = 2097152;
  const TOKEN = /^[0-9a-f]{64}$/;
  const host = window.parent;
  const Spawn = window.Worker;
  const encoder = new TextEncoder();
  const blobUrl = URL.createObjectURL.bind(URL);

  const harden = function harden(scope) {
    const names = [
      "RTCPeerConnection",
      "webkitRTCPeerConnection",
      "RTCDataChannel",
      "RTCRtpSender",
      "RTCRtpReceiver",
      "RTCIceTransport",
      "WebSocket",
      "WebSocketStream",
      "WebTransport",
      "EventSource",
      "fetch",
      "XMLHttpRequest",
      "BroadcastChannel",
      "Worker",
      "SharedWorker",
      "WebAssembly",
      "Notification",
      "importScripts",
      "caches",
      "open",
      "showOpenFilePicker",
      "showSaveFilePicker",
      "showDirectoryPicker",
    ];
    const lock = (target, name) => {
      if (Object.prototype.hasOwnProperty.call(target, name)) {
        const current = Object.getOwnPropertyDescriptor(target, name);
        if (current !== undefined && current.configurable === false) {
          return current.value === undefined && current.get === undefined;
        }
      }
      Object.defineProperty(target, name, { value: undefined, writable: false, configurable: false, enumerable: false });
      return true;
    };
    const failed = [];
    for (const name of names) {
      for (let target = scope; target !== null; target = Object.getPrototypeOf(target)) {
        if ((target === scope || Object.prototype.hasOwnProperty.call(target, name)) && !lock(target, name)) {
          failed.push(name);
        }
      }
    }
    const navigator = scope.navigator;
    if (navigator !== undefined && navigator !== null) {
      for (const name of ["sendBeacon", "serviceWorker", "locks", "storage", "clipboard", "mediaDevices", "credentials"]) {
        for (let target = navigator; target !== null; target = Object.getPrototypeOf(target)) {
          if ((target === navigator || Object.prototype.hasOwnProperty.call(target, name)) && !lock(target, name)) {
            failed.push(`navigator.${name}`);
          }
        }
      }
    }
    for (const name of names) {
      if (scope[name] !== undefined) {
        failed.push(name);
      }
    }
    if (navigator !== undefined && navigator !== null && navigator.sendBeacon !== undefined) {
      failed.push("navigator.sendBeacon");
    }
    if (String(scope.origin) !== "null") {
      failed.push("origin");
    }
    try {
      scope.indexedDB.open("rcord-sandbox");
      failed.push("indexedDB");
    } catch (error) {
      if (error === null || typeof error !== "object" || error.name !== "SecurityError") {
        failed.push("indexedDB");
      }
    }
    if (failed.length > 0) {
      throw new TypeError(`rcord : isolation incomplète (${failed.slice(0, 4).join(", ")})`);
    }
  };

  const prelude = function prelude(scope, info, codeUrl, load) {
    const send = scope.postMessage.bind(scope);
    const listen = scope.addEventListener.bind(scope);
    for (let target = scope; target !== null; target = Object.getPrototypeOf(target)) {
      if (target === scope || Object.prototype.hasOwnProperty.call(target, "postMessage")) {
        Object.defineProperty(target, "postMessage", { value: undefined, writable: false, configurable: false, enumerable: false });
      }
    }
    const EVENTS = ["action", "command", "voice", "presence", "activity", "ui"];
    const pending = new Map();
    const handlers = new Map();
    let counter = 0;
    const write = (value) => send(JSON.stringify(value));
    const call = (method, params) =>
      new Promise((resolve, reject) => {
        counter += 1;
        pending.set(counter, { resolve, reject });
        write({ id: counter, method, params: params === undefined ? null : params });
      });
    listen("message", (event) => {
      const text = event.data;
      if (typeof text !== "string") {
        return;
      }
      let message;
      try {
        message = JSON.parse(text);
      } catch (error) {
        return;
      }
      if (message === null || typeof message !== "object") {
        return;
      }
      if (message.type === "ping") {
        write({ pong: message.n });
        return;
      }
      if (message.type === "response") {
        const waiting = pending.get(message.id);
        if (waiting === undefined) {
          return;
        }
        pending.delete(message.id);
        if (message.ok === true) {
          waiting.resolve(message.result);
        } else {
          const failure = new Error(String(message.error && message.error.message));
          failure.code = String(message.error && message.error.code);
          waiting.reject(failure);
        }
        return;
      }
      if (message.type === "event") {
        const listeners = handlers.get(message.event);
        if (listeners !== undefined) {
          for (const handler of listeners) {
            queueMicrotask(() => handler(message.data));
          }
        }
      }
    });
    const subscribe = (name, handler) => {
      if (!EVENTS.includes(name) || typeof handler !== "function") {
        throw new TypeError("rcord.on(événement, fonction) attendu");
      }
      const listeners = handlers.get(name) ?? new Set();
      listeners.add(handler);
      handlers.set(name, listeners);
    };
    const unsubscribe = (name, handler) => {
      handlers.get(name)?.delete(handler);
    };
    const sdk = Object.freeze({
      version: 1,
      plugin: Object.freeze({ id: String(info.id), name: String(info.name), version: String(info.version) }),
      permissions: Object.freeze(info.permissions.map(String)),
      on: subscribe,
      off: unsubscribe,
      ui: Object.freeze({
        setToolbarButton: (spec) => call("ui.setToolbarButton", spec),
        clearToolbarButton: () => call("ui.clearToolbarButton"),
        setPanel: (spec) => call("ui.setPanel", spec),
        clearPanel: () => call("ui.clearPanel"),
        setBadge: (spec) => call("ui.setBadge", spec),
        clearBadge: () => call("ui.clearBadge"),
      }),
      commands: Object.freeze({
        register: (spec) => call("commands.register", spec),
        unregister: (name) => call("commands.unregister", { name }),
        reply: (invocation, content) =>
          call("commands.reply", typeof content === "string" ? { invocation, text: content } : { ...content, invocation }),
      }),
      storage: Object.freeze({
        get: (key) => call("storage.get", { key }),
        set: (key, value) => call("storage.set", { key, value }),
        remove: (key) => call("storage.remove", { key }),
        keys: () => call("storage.keys"),
      }),
      notify: Object.freeze({
        toast: (text) => call("notify.toast", { text }),
      }),
      sounds: Object.freeze({
        override: (sound, file) => call("sounds.override", { sound, file }),
        reset: (sound) => call("sounds.reset", { sound }),
      }),
      theme: Object.freeze({
        setCss: (css) => call("theme.setCss", { css }),
        clearCss: () => call("theme.clearCss"),
      }),
    });
    Object.defineProperty(scope, "rcord", { value: sdk, writable: false, configurable: false, enumerable: true });
    write({ ready: 1 });
    load(codeUrl);
  };

  const bytes = (text) => (text.length > LIMIT ? text.length : text.length * 3 <= LIMIT ? text.length : encoder.encode(text).length);
  let token = null;
  let worker = null;
  const tell = (kind, payload) => host.postMessage(`${token}${kind}${payload}`, "*");

  const start = (code, info) => {
    const codeUrl = blobUrl(new Blob(['"use strict";\n', code], { type: "text/javascript" }));
    const boot = [
      '"use strict";\n',
      `((load) => {\n(${harden.toString()})(self);\n(${prelude.toString()})(self, ${JSON.stringify(info)}, ${JSON.stringify(codeUrl)}, load);\n})(self.importScripts.bind(self));\n`,
    ];
    worker = new Spawn(blobUrl(new Blob(boot, { type: "text/javascript" })));
    worker.onmessage = (event) => {
      const text = event.data;
      if (typeof text !== "string") {
        tell("t", "");
        return;
      }
      const size = bytes(text);
      if (size > LIMIT) {
        tell("s", String(size));
        return;
      }
      tell("m", text);
    };
    worker.onmessageerror = () => tell("t", "");
    worker.onerror = (event) => {
      event.preventDefault();
      tell("c", String(event.message || "erreur").slice(0, 200));
    };
  };

  harden(window);

  window.addEventListener("message", (event) => {
    if (event.source !== host || typeof event.data !== "string") {
      return;
    }
    const text = event.data;
    if (token === null) {
      if (text.length > INIT_LIMIT || text.charAt(64) !== "i" || !TOKEN.test(text.slice(0, 64))) {
        return;
      }
      let init;
      try {
        init = JSON.parse(text.slice(65));
      } catch (error) {
        return;
      }
      if (init === null || typeof init.code !== "string" || typeof init.info !== "object" || init.info === null || !Array.isArray(init.info.permissions)) {
        return;
      }
      token = text.slice(0, 64);
      start(init.code, init.info);
      return;
    }
    if (worker === null || text.length > HOST_LIMIT + 65 || text.charAt(64) !== "m" || text.slice(0, 64) !== token) {
      return;
    }
    worker.postMessage(text.slice(65));
  });
})();
