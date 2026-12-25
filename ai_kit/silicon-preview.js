// silicon-preview.js — zero-dependency browser shim for /generative ui
// Executes the exact same s-* reactive attributes that SiliconUI runs natively in Rust.
(function () {
  if (window.__siliconPreviewLoaded) return;
  window.__siliconPreviewLoaded = true;

  let _state = Object.assign({}, window.__SILICON_INITIAL_STATE__ || {});
  const _templates = new WeakMap();

  function lookup(scope, path) {
    const parts = String(path).split('.');
    let cur = scope[parts[0]];
    for (let i = 1; i < parts.length && cur != null; i++) cur = cur[parts[i]];
    return cur;
  }

  function evalExpr(expr, scope) {
    try {
      const keys = Object.keys(scope);
      const vals = keys.map((k) => scope[k]);
      return new Function(...keys, `return (${expr});`)(...vals);
    } catch (_) {
      return undefined;
    }
  }

  function applyNode(el, scope) {
    if (el.nodeType !== 1) return;

    const ifExpr = el.getAttribute('s-if');
    if (ifExpr !== null) {
      el.style.display = evalExpr(ifExpr, scope) ? '' : 'none';
    }
    const textExpr = el.getAttribute('s-text');
    if (textExpr !== null) {
      const v = evalExpr(textExpr, scope);
      el.textContent = v == null ? '' : String(v);
    }
    const clsExpr = el.getAttribute('s-class');
    if (clsExpr !== null) {
      for (const pair of clsExpr.split(',')) {
        const idx = pair.indexOf(':');
        if (idx === -1) continue;
        const cls = pair.slice(0, idx).trim();
        const cond = pair.slice(idx + 1).trim();
        el.classList.toggle(cls, !!evalExpr(cond, scope));
      }
    }
    const styleExpr = el.getAttribute('s-style');
    if (styleExpr !== null) {
      for (const pair of styleExpr.split(';')) {
        const idx = pair.indexOf(':');
        if (idx === -1) continue;
        const prop = pair.slice(0, idx).trim();
        const val = evalExpr(pair.slice(idx + 1).trim(), scope);
        if (val != null) el.style.setProperty(prop, String(val));
      }
    }
    const clickExpr = el.getAttribute('s-on:click');
    if (clickExpr !== null && !el.__siliconBound) {
      el.__siliconBound = true;
      el.addEventListener('click', () => runActions(clickExpr, scope));
    }
    const valBind = el.getAttribute('s-value');
    if (valBind !== null && !el.__siliconBoundVal) {
      el.__siliconBoundVal = true;
      el.value = lookup(scope, valBind) ?? '';
      el.addEventListener('input', () => {
        _state[valBind] = el.value;
        render();
      });
    }
    for (const ch of Array.from(el.children)) {
      if (ch.hasAttribute('s-for')) {
        renderFor(ch, scope);
      } else {
        applyNode(ch, scope);
      }
    }
  }

  function renderFor(tpl, scope) {
    if (!tpl.parentNode) return;
    let clones = _templates.get(tpl);
    if (clones) clones.forEach((n) => n.remove());
    clones = [];
    const expr = tpl.getAttribute('s-for');
    const m = expr.match(/^(\w+)(?:\s*,\s*(\w+))?\s+in\s+(.+)$/);
    if (!m) return;
    const [, itemName, idxName, listExpr] = m;
    const list = evalExpr(listExpr, scope);
    tpl.style.display = 'none';
    if (Array.isArray(list)) {
      list.forEach((item, idx) => {
        const clone = tpl.cloneNode(true);
        clone.removeAttribute('s-for');
        clone.style.display = '';
        const sub = Object.assign({}, scope, { [itemName]: item });
        if (idxName) sub[idxName] = idx;
        tpl.parentNode.insertBefore(clone, tpl);
        applyNode(clone, sub);
        clones.push(clone);
      });
    }
    _templates.set(tpl, clones);
  }

  function runActions(spec, scope) {
    const api = {
      set: (k, v) => { _state[k] = v; render(); },
      emit: (ev, payload) => {
        console.log('[SiliconUI preview emit]', ev, payload);
        if (window.onSiliconEvent) window.onSiliconEvent(ev, payload);
      },
    };
    const full = Object.assign({}, scope, api);
    try {
      const keys = Object.keys(full);
      const vals = keys.map((k) => full[k]);
      new Function(...keys, spec)(...vals);
    } catch (e) {
      console.warn('[SiliconUI preview]', e);
    }
  }

  function render() {
    applyNode(document.body, _state);
  }

  window.siliconSetState = function (patch) {
    Object.assign(_state, patch || {});
    render();
  };
  document.addEventListener('DOMContentLoaded', render);
})();
