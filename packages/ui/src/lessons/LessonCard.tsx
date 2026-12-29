// Beginner lessons (D-119): the small card beside the canvas, against the properties panel (like the
// function drawer, never a modal). Four views: the list of lessons, a running step, a finished lesson
// and a paused lesson folded to a tab. The card takes the focus only after one of its own buttons that
// replaces the view (its new heading, so a screen reader reads the new step): the user works in the app.

import { Trans, useTranslation } from 'react-i18next';
import { useEffect, useState, type ReactNode } from 'react';
import { useStore } from 'zustand';
import { CircleCheckBig, ExternalLink, GraduationCap, Info, Pause, Play, RotateCcw, SkipForward, X } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { coarsePointer } from '../app/device';
import { lessonById, LESSONS, type Lesson } from './lessons';
import { availableLessons, closeLessons, lessonsStore, pauseLesson, showLessonList, skipStep, startLesson, type LessonsState } from './state';

const BOLD = { b: <strong /> };

export function LessonCard() {
  const { t } = useTranslation();
  const c = useController();
  const st = useStore(lessonsStore(c), (s) => s);
  const hasKeyboard = useApp((s) => s.hasKeyboard);
  // A button that replaces the view (Start, Pause, Resume, Next lesson, All lessons) would leave the focus on
  // <body>: move it to the new view's heading instead.
  const [focusAsk, setFocusAsk] = useState(0);
  useEffect(() => {
    if (focusAsk) document.querySelector<HTMLElement>('.k-lesson .k-lesson-focus')?.focus();
  }, [focusAsk]);
  const then = (run: () => void) => () => {
    run();
    setFocusAsk((n) => n + 1);
  };
  if (!st.open) return null;
  const close = (
    <button type="button" className="k-icon-btn small" aria-label={t('lessons.card.close')} title={t('lessons.card.close')} onClick={() => closeLessons(c)}>
      <X size={14} />
    </button>
  );
  if (!st.lesson) return <LessonList st={st} close={close} then={then} />;
  const lesson = lessonById(st.lesson);
  const title = t(`lessons.${lesson.id}.title`);

  if (st.paused) {
    return (
      <aside className="k-lesson paused" aria-label={t('lessons.card.title')}>
        <GraduationCap size={16} aria-hidden className="k-lesson-icon" />
        <span className="k-lesson-paused-text k-lesson-focus" tabIndex={-1}>
          {t('lessons.card.paused')} · {title}
        </span>
        <button type="button" className="k-btn primary small" onClick={then(() => pauseLesson(c, false))}>
          <Play size={13} aria-hidden /> {t('lessons.card.resume')}
        </button>
        {close}
      </aside>
    );
  }

  const step = lesson.steps[st.step];
  if (!step) {
    const nextLesson = availableLessons(c).find((l) => l.id !== lesson.id && !st.done.includes(l.id));
    return (
      <aside className="k-lesson" aria-labelledby="k-lesson-title">
        <header className="k-lesson-head">
          <CircleCheckBig size={18} aria-hidden className="k-lesson-icon ok" />
          <div className="k-lesson-titles">
            <span className="k-lesson-kind">{title}</span>
            <h3 id="k-lesson-title" className="k-lesson-focus" tabIndex={-1}>
              {t('lessons.card.finished')}
            </h3>
          </div>
          {close}
        </header>
        <p className="k-lesson-text" aria-live="polite">
          {t(`lessons.${lesson.id}.finish`)}
        </p>
        <footer className="k-lesson-foot">
          <button type="button" className="k-btn ghost small" onClick={then(() => showLessonList(c))}>
            {t('lessons.card.all')}
          </button>
          {nextLesson && (
            <button type="button" className="k-btn primary small" onClick={then(() => startLesson(c, nextLesson.id))}>
              {t('lessons.card.next')}: {t(`lessons.${nextLesson.id}.title`)}
            </button>
          )}
        </footer>
      </aside>
    );
  }

  const names = Object.fromEntries(Object.entries(step.names ?? {}).map(([k, key]) => [k, t(key).replace(/…$/, '')]));
  const total = lesson.steps.length;
  const context = coarsePointer() ? 'touch' : undefined; // the texts with `_touch`: no mouse, no keys, no "on the right"
  return (
    <aside className="k-lesson" aria-labelledby="k-lesson-title">
      <header className="k-lesson-head">
        <GraduationCap size={18} aria-hidden className="k-lesson-icon" />
        <div className="k-lesson-titles">
          <span className="k-lesson-kind">
            {title} · {t('lessons.card.stepOf', { n: st.step + 1, total })}
          </span>
          <h3 id="k-lesson-title" className="k-lesson-focus" tabIndex={-1}>
            {t(`lessons.${lesson.id}.steps.${step.id}.title`)}
          </h3>
        </div>
        <button type="button" className="k-icon-btn small" aria-label={t('lessons.card.pause')} title={t('lessons.card.pause')} onClick={then(() => pauseLesson(c, true))}>
          <Pause size={14} />
        </button>
        {close}
      </header>
      <div className="k-lesson-progress" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={st.step} aria-label={title}>
        <span style={{ inlineSize: `${(st.step / total) * 100}%` }} />
      </div>
      <p className="k-lesson-text" aria-live="polite">
        <Trans i18nKey={`lessons.${lesson.id}.steps.${step.id}.body`} context={context} values={names} components={BOLD} />
        {context && step.keys && hasKeyboard && <> {t('lessons.card.keys')}</>}
      </p>
      {st.missing && (
        <p className="k-lesson-lost">
          <Info size={14} aria-hidden /> {t(step.lost === 'select' ? 'lessons.card.lostSelect' : step.lost === 'order' ? 'lessons.card.lostOrder' : 'lessons.card.lost', { order: t('sequence.title'), panel: t('props.title'), context })}
        </p>
      )}
      <footer className="k-lesson-foot">
        <button type="button" className="k-btn ghost small" onClick={() => startLesson(c, lesson.id)}>
          <RotateCcw size={13} aria-hidden /> {t('lessons.card.restart')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => skipStep(c)}>
          <SkipForward size={13} aria-hidden /> {t('lessons.card.skip')}
        </button>
      </footer>
    </aside>
  );
}

function LessonList({ st, close, then }: { st: LessonsState; close: ReactNode; then: (run: () => void) => () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const canRun = new Set(availableLessons(c).map((l) => l.id));
  const row = (l: Lesson, i: number) => {
    const done = st.done.includes(l.id);
    return (
      <li key={l.id} className={`k-lesson-row${done ? ' done' : ''}`}>
        <span className="k-lesson-num" aria-hidden>
          {done ? <CircleCheckBig size={16} /> : i + 1}
        </span>
        <div className="k-lesson-row-text">
          <span>
            <strong>{t(`lessons.${l.id}.title`)}</strong>
            <span className="k-lesson-meta">
              {' · '}
              {canRun.has(l.id) ? t('lessons.card.minutes', { n: l.minutes }) : t('lessons.card.desktopOnly')}
              {done && ` · ${t('lessons.card.done')}`}
            </span>
          </span>
          <span className="k-lesson-sub">
            {t(`lessons.${l.id}.summary`)}
          </span>
        </div>
        {canRun.has(l.id) ? (
          <button type="button" className={`k-btn small${done ? ' ghost' : ' primary'}`} onClick={then(() => startLesson(c, l.id))} aria-label={`${done ? t('lessons.card.again') : t('lessons.card.start')}: ${t(`lessons.${l.id}.title`)}`}>
            {done ? t('lessons.card.again') : t('lessons.card.start')}
          </button>
        ) : (
          <button type="button" className="k-btn ghost small" onClick={() => void c.engine.host.openUrl('https://kasnak.org').catch(() => undefined)} title={t('lessons.card.getDesktop')} aria-label={t('lessons.card.getDesktop')}>
            <ExternalLink size={13} aria-hidden />
          </button>
        )}
      </li>
    );
  };
  return (
    <aside className="k-lesson" aria-labelledby="k-lesson-title">
      <header className="k-lesson-head">
        <GraduationCap size={18} aria-hidden className="k-lesson-icon" />
        <div className="k-lesson-titles">
          <h3 id="k-lesson-title" className="k-lesson-focus" tabIndex={-1}>
            {st.offer ? t('lessons.card.offerTitle') : t('lessons.card.title')}
          </h3>
        </div>
        {close}
      </header>
      <p className="k-lesson-text">{st.offer ? t('lessons.card.offerIntro') : t('lessons.card.intro')}</p>
      <ol className="k-lesson-list">{LESSONS.map(row)}</ol>
      {st.offer && (
        <footer className="k-lesson-foot">
          <button type="button" className="k-btn ghost small" onClick={() => closeLessons(c)}>
            {t('lessons.card.notNow')}
          </button>
        </footer>
      )}
    </aside>
  );
}
