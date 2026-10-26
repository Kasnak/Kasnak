// "Save selection as element" (LB-07) and "Rename" of my elements: the body of the
// 'elements.saveElement' function in the function panel. After saving, the library opens on My elements.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../app/context';
import { FnBody } from './FnBody';
import { elementsStore, useElements } from './state';
import { closeElementsFn, openLibrary } from './functions';
import { setPanelPrefs } from './prefs';
import { renameElement, saveSelectionAsElement } from './userElements';

export function SavePanel({ renameId }: { renameId?: string }) {
  const { t } = useTranslation();
  const c = useController();
  const count = useApp((s) => s.selection.length);
  const existing = useElements((s) => (renameId ? s.mine.find((e) => e.id === renameId) : undefined));
  const [name, setName] = useState(() => existing?.name ?? suggestedName(c));
  const [tags, setTags] = useState(() => existing?.tags.join(' ') ?? '');
  const close = () => closeElementsFn(c, 'save');
  const submit = () => {
    const n = name.trim();
    if (!n) return;
    if (existing) renameElement(c, existing.id, n);
    else if (!saveSelectionAsElement(c, n, tags.split(/\s+/).filter(Boolean))) return;
    if (existing) {
      close();
      return;
    }
    setPanelPrefs(c, { category: 'mine' });
    elementsStore(c).setState({ query: '' });
    openLibrary(c, true);
  };
  return (
    <FnBody
      className="k-el-save"
      actions={
        <>
          <button type="button" className="k-btn ghost" onClick={close}>
            {t('elements.frame.cancel')}
          </button>
          <button type="submit" form="k-el-save-form" className="k-btn primary" disabled={!name.trim() || (!existing && count === 0)}>
            {t('elements.save.save')}
          </button>
        </>
      }
    >
      {!existing && <p className="k-el-hint">{count ? t('elements.save.description') : t('elements.save.nothing')}</p>}
      <form
        id="k-el-save-form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <div className="k-el-row">
          <label htmlFor="k-el-name">{t('elements.save.name')}</label>
          <input id="k-el-name" className="k-input" value={name} autoFocus maxLength={80} onChange={(e) => setName(e.target.value)} />
        </div>
        {!existing && (
          <div className="k-el-row">
            <label htmlFor="k-el-tags">{t('elements.save.tags')}</label>
            <input id="k-el-tags" className="k-input" value={tags} title={t('elements.save.tagsHint')} onChange={(e) => setTags(e.target.value)} />
          </div>
        )}
      </form>
    </FnBody>
  );
}

function suggestedName(c: ReturnType<typeof useController>): string {
  const s = c.store.getState();
  const first = s.design?.objects.find((o) => s.selection.includes(o.id));
  if (!first) return '';
  if (first.shape.type === 'text') return first.shape.text.split('\n')[0].slice(0, 40);
  return first.name;
}
