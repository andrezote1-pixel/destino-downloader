import { describe, expect, it } from 'vitest';
import pt from '../static/_locales/pt_BR/messages.json';
import { t } from '../src/shared/i18n';

const placeholders = (message: string) => [...message.matchAll(/\$(\w+)\$/g)].map((m) => m[1]).sort();

describe('extension translations (Destino Downloader: só português do Brasil)', () => {
  it('has a non-empty message for every key, with its placeholders declared', () => {
    for (const key of Object.keys(pt) as Array<keyof typeof pt>) {
      const entry = pt[key] as { message: string; placeholders?: Record<string, unknown> };
      expect(entry.message.trim(), key).not.toBe('');
      const used = placeholders(entry.message).filter((p) => p !== undefined);
      for (const name of used) expect(Object.keys(entry.placeholders ?? {}), `${key}: $${name}$`).toContain(name);
    }
  });

  it('substitutes values in the fallback', () => {
    expect(t('sentMany', '3')).toBe('3 itens enviados ao Destino Downloader');
    expect(t('captureMimeTypesHint', ['/', '-', '*'])).toBe('Um por linha. Itens terminados em /, - ou * valem como prefixo.');
  });
});
