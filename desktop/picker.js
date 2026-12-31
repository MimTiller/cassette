/* global picker */
picker.onSources((sources) => {
  const main = document.querySelector('main');
  for (const [title, some] of [['Screens', sources.filter((s) => s.screen)], ['Windows', sources.filter((s) => !s.screen)]]) {
    if (!some.length) continue;
    const head = document.createElement('h2');
    head.textContent = title;
    const all = document.createElement('div');
    all.className = 'all';
    for (const source of some) {
      const one = document.createElement('button');
      const picture = document.createElement('img');
      picture.src = source.picture;
      picture.alt = '';
      const name = document.createElement('span');
      name.textContent = source.name;
      one.append(picture, name);
      one.addEventListener('click', () => picker.pick(source.id));
      all.append(one);
    }
    main.append(head, all);
  }
  document.querySelector('button')?.focus();
});
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') window.close(); });
