

import { createI18n } from 'vue-i18n';

import en from './en.json';

import fr from './fr.json';
import de from './de.json';
import nl from './nl.json';
import sv from './sv.json';
import el from './el.json';
import it from './it.json';
import es from './es.json';
import ru from './ru.json';

import ko from './ko.json';
import zh from './zh.json';
import jp from './jp.json';

import hi from './hi.json';
import ta from './ta.json';
import te from './te.json';

const MESSAGES = {
  en, fr, de, nl, sv, el, it, es, ru, ko, zh, jp, hi, ta, te,
} as const;

export type LocaleKey = keyof typeof MESSAGES;


function resolveInitialLocale(): LocaleKey {
  const stored = localStorage.getItem('zt.locale');
  if (stored && stored in MESSAGES) return stored as LocaleKey;

  const nav = navigator.language?.toLowerCase() || '';
  const candidates: string[] = [];
  if (nav) {
    candidates.push(nav);
    const short = nav.split('-')[0];
    if (short && short !== nav) candidates.push(short);
  }
  for (const c of candidates) {
    if ((MESSAGES as any)[c]) return c as LocaleKey;
  }
  return 'en';
}


export const i18n = createI18n({
  legacy: false,
  locale: resolveInitialLocale(),
  fallbackLocale: 'en',
  messages: MESSAGES,
  warnHtmlMessage: false
});


export function setLocale(locale: string) {
  const key = (locale in MESSAGES ? locale : 'en') as LocaleKey;
  i18n.global.locale.value = key;
  localStorage.setItem('zt.locale', key);
}

