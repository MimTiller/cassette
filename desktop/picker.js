/* global picker */
picker.onSources(({ things, apps, can, windows }) => {
  const main = document.querySelector('main');
  const sound = document.getElementById('sound');
  const share = document.getElementById('share');
  let chosen = null;
  let byHand = false;

  const option = (value, name) => { const o = document.createElement('option'); o.value = value; o.textContent = name; return o; };
  const offer = () => {
    const was = sound.value;
    sound.replaceChildren(option('all', 'Whole computer (without this call)'));
    if (chosen && windows && !chosen.screen) sound.append(option(chosen.sound, `Only this window: ${chosen.name}`));
    for (const app of apps) sound.append(option(`app:${app.id}`, `Only ${app.name}`));
    sound.append(option('none', 'No sound'));
    if (!can) sound.replaceChildren(option('none', 'Not possible on this computer'));
    const wanted = byHand ? was : chosen ? chosen.sound : 'all';
    sound.value = [...sound.options].some((o) => o.value === wanted) ? wanted : can ? 'all' : 'none';
    sound.disabled = !can;
  };
  const go = () => { if (chosen) picker.pick(chosen.id, sound.value); };

  for (const [title, some] of [['Screens', things.filter((s) => s.screen)], ['Windows', things.filter((s) => !s.screen)]]) {
    if (!some.length) continue;
    const head = document.createElement('h2');
    head.textContent = title;
    const all = document.createElement('div');
    all.className = 'all';
    for (const thing of some) {
      const one = document.createElement('button');
      const picture = document.createElement('img');
      picture.src = thing.picture;
      picture.alt = '';
      const name = document.createElement('span');
      name.textContent = thing.name;
      one.append(picture, name);
      const choose = () => {
        chosen = thing;
        main.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', String(b === one)));
        share.disabled = false;
        offer();
      };
      one.addEventListener('click', choose);
      one.addEventListener('dblclick', () => { choose(); go(); });
      all.append(one);
    }
    main.append(head, all);
  }
  sound.addEventListener('change', () => { byHand = true; });
  share.addEventListener('click', go);
  offer();
  main.querySelector('button')?.click();
});
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') window.close(); });
