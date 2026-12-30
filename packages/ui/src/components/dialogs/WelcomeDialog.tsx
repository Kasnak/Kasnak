// First launch: language, machine ("I don't know" → generic) and three starter templates.

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowLeft, ArrowRight, CircleHelp, FilePlus, Languages } from 'lucide-react';
import type { KObject, Thread } from '@kasnak/engine-api';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { LanguageSelect } from './SimpleDialogs';
import { buildTemplates, type Template } from '../../app/templates';
import { pathToSvg } from '../../lib/bezier';
import { machineLabel } from '../../app/labels';
import { Disclosure } from '../common/controls';
import { LANGUAGES, matchLanguage } from '../../i18n';
import { MachineBrowser } from '../../machines/MachineBrowser';
import { GENERIC_BRAND } from '../../machines/machineList';
// ui-library (K3, LB-11): the user's own templates next to the starters
import { TemplateGallery } from '../../library';

function TemplatePreview({ tpl }: { tpl: Template }) {
  return (
    <svg viewBox="-50 -50 100 100" className="k-template-svg" aria-hidden="true">
      {tpl.objects.map((o) => {
        const color = tpl.palette[o.thread]?.color ?? '#888';
        if (o.shape.type === 'path') {
          const d = pathToSvg(o.shape.path);
          const closed = o.shape.path.subpaths.every((s) => s.closed);
          if (o.stitch.type === 'fill' || (o.stitch.type === 'satin' && closed)) return <path key={o.id} d={d} fill={color} fillRule="evenodd" />;
          const w = o.stitch.type === 'satin' ? o.stitch.width : 0.8;
          return <path key={o.id} d={d} fill="none" stroke={color} strokeWidth={w} strokeLinejoin="round" />;
        }
        if (o.shape.type === 'text') {
          return (
            <g key={o.id}>
              <defs>
                <path id={`arc-${o.id}`} d="M -42 6 A 45 45 0 0 1 42 6" />
              </defs>
              <text fontSize={14} fontWeight={700} fill={color} textAnchor="middle" fontFamily="system-ui, sans-serif">
                <textPath href={`#arc-${o.id}`} startOffset="50%">
                  {o.shape.text}
                </textPath>
              </text>
            </g>
          );
        }
        return null;
      })}
    </svg>
  );
}

export function WelcomeDialog({ startAt }: { startAt?: 'templates' }) {
  const { t } = useTranslation();
  const c = useController();
  const language = useApp((s) => s.language);
  // The apps for phones and tablets start in English: the phone's own language is one tap away (D-121).
  const own = c.engine.platform === 'mobile' ? LANGUAGES.find((l) => l.id === matchLanguage(navigator.language) && l.id !== language) : undefined;
  const machines = useApp((s) => s.machines);
  // Only a machine the user chose before is preselected (UX F13).
  const initial = useApp((s) => s.defaultMachine ?? null);
  const [step, setStep] = useState<1 | 2>(startAt === 'templates' ? 2 : 1);
  // Opened straight at the templates: the machine step was never shown, so don't save one.
  const [askedMachine, setAskedMachine] = useState(startAt !== 'templates');
  const [machine, setMachine] = useState<string | null>(initial);
  const [unknown, setUnknown] = useState(false);
  const templates = useMemo(() => buildTemplates(t), [t, language]);
  const empty = useApp((s) => (s.design?.objects.length ?? 0) === 0);

  // "I don't know" → the most common home format, PES (UX F13).
  const commonMachine = machines.find((m) => m.formats[0] === 'pes') ?? machines.find((m) => m.formats.includes('pes')) ?? machines[0];
  const machineId = !askedMachine ? null : unknown ? (commonMachine?.id ?? null) : machine;
  const finish = (tpl: { id: string; objects: KObject[]; palette: Thread[] } | null) =>
    void c.finishWelcome(machineId, tpl?.objects ?? null, tpl?.palette ?? null, tpl ? t(`templates.${tpl.id}`) : undefined);
  // ui-library (K3): with tabs, a starter template (or an empty design) on top of existing work opens in a new tab.
  const startTemplate = async (tpl: Template | null) => {
    if (!empty && c.tabsSupported) {
      c.closeDialog();
      await c.newTab();
    }
    finish(tpl);
  };

  return (
    <Modal
      open
      outsideClose={false}
      onClose={() => finish(null)}
      title={step === 1 ? t('welcome.title') : t('welcome.startTitle')}
      description={step === 1 ? t('welcome.subtitle') : t('welcome.startSubtitle')}
      size="lg"
      className="k-welcome"
      footer={
        step === 1 ? (
          <>
            <button type="button" className="k-btn ghost" onClick={() => void c.finishWelcome(null, null, null)}>
              {t('welcome.skip')}
            </button>
            <button type="button" className="k-btn primary" disabled={!machine && !unknown} onClick={() => setStep(2)}>
              {t('common.next')} <ArrowRight size={15} aria-hidden />
            </button>
          </>
        ) : (
          <button
            type="button"
            className="k-btn ghost"
            onClick={() => {
              setAskedMachine(true);
              setStep(1);
            }}
          >
            <ArrowLeft size={15} aria-hidden /> {t('common.back')}
          </button>
        )
      }
    >
      {step === 1 && (
        <>
          <div className="k-welcome-row">
            <span className="k-field-label">
              <Languages size={16} aria-hidden /> {t('settings.language')}
            </span>
            <LanguageSelect />
            {own && (
              <button type="button" className="k-btn" lang={own.id} onClick={() => void c.setLanguage(own.id)}>
                {own.name}
              </button>
            )}
          </div>
          <p className="k-field-hint">{t('settings.betaNote')}</p>
          <h4 className="k-welcome-h">{t('welcome.machineQuestion')}</h4>
          <div className="k-machine-grid" role="radiogroup" aria-label={t('machine.machine')}>
            {/* MA-01: the generic profiles (and a model found below); every model is in "Find my machine" */}
            {machines.filter((m) => m.brand === GENERIC_BRAND || m.id === machine).map((m) => (
              <button
                key={m.id}
                type="button"
                role="radio"
                aria-checked={!unknown && machine === m.id}
                className={`k-machine-card${!unknown && machine === m.id ? ' selected' : ''}`}
                onClick={() => {
                  setMachine(m.id);
                  setUnknown(false);
                }}
              >
                <span className="k-machine-name">{machineLabel(t, m)}</span>
                <span className="k-machine-sub">
                  {m.formats.map((f) => f.toUpperCase()).join(', ')} · {t('machine.needles', { count: m.needles })}
                </span>
              </button>
            ))}
            <button
              type="button"
              role="radio"
              aria-checked={unknown}
              className={`k-machine-card unknown${unknown ? ' selected' : ''}`}
              onClick={() => setUnknown(true)}
            >
              <span className="k-machine-name">
                <CircleHelp size={15} aria-hidden /> {t('welcome.dontKnow')}
              </span>
              <span className="k-machine-sub">{t('welcome.dontKnowSub')}</span>
            </button>
          </div>
          <Disclosure title={t('machineList.findModel')}>
            <MachineBrowser
              value={unknown ? null : machine}
              onPick={(m) => {
                setMachine(m.id);
                setUnknown(false);
              }}
            />
          </Disclosure>
        </>
      )}
      {step === 2 && (
        <div className="k-template-grid">
          {templates.map((tpl) => (
            <button key={tpl.id} type="button" className="k-template-card" disabled={!empty && !c.tabsSupported} onClick={() => void startTemplate(tpl)}>
              <TemplatePreview tpl={tpl} />
              <span className="k-template-title">{t(`templates.${tpl.id}`)}</span>
              <span className="k-template-sub">{t(`templates.${tpl.id}Sub`)}</span>
            </button>
          ))}
          <button type="button" className="k-template-card blank" onClick={() => void startTemplate(null)}>
            <span className="k-template-blank">
              <FilePlus size={30} aria-hidden />
            </span>
            <span className="k-template-title">{t('templates.blank')}</span>
            <span className="k-template-sub">{t('templates.blankSub')}</span>
          </button>
          {!empty && !c.tabsSupported && <p className="k-muted k-span-all">{t('templates.notEmpty')}</p>}
        </div>
      )}
      {step === 2 && <TemplateGallery />}
    </Modal>
  );
}
