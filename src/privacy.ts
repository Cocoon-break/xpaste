import { english } from './locale';
import policies from './mas-privacy.json';

export function mountPrivacy(syncDialogOpen: () => void) {
  const dialog = document.querySelector<HTMLDialogElement>('#privacy')!;
  const body = dialog.querySelector<HTMLElement>('#privacyBody')!;
  const title = dialog.querySelector('h2')!;
  const date = dialog.querySelector('time')!;
  const language = dialog.querySelector<HTMLButtonElement>('#privacyLanguage')!;
  let inEnglish = english;

  function render() {
    const policy = inEnglish ? policies.en : policies.zh;
    title.lang = body.lang = inEnglish ? 'en' : 'zh-CN';
    title.textContent = policy.title;
    date.dateTime = date.textContent = policy.date;
    language.lang = inEnglish ? 'zh-CN' : 'en';
    language.textContent = inEnglish ? '简体中文' : 'English';
    body.replaceChildren();
    for (const [tag, text] of policy.blocks) {
      const block = document.createElement(tag === 'h2' ? 'h3' : 'p');
      block.textContent = text;
      body.append(block);
    }
    body.scrollTop = 0;
  }

  function show() {
    inEnglish = english;
    render();
    dialog.showModal();
    dialog.classList.add('is-shown');
    body.focus();
    syncDialogOpen();
  }
  language.addEventListener('click', () => { inEnglish = !inEnglish; render(); });
  dialog.querySelector('#privacyClose')!.addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => dialog.classList.remove('is-shown'));
  document.querySelector<HTMLElement>('#privacyRow')!.hidden = false;
  document.querySelector('#settingsPrivacy')!.addEventListener('click', show);
  document.querySelector('#obPrivacy')!.addEventListener('click', show);
}
