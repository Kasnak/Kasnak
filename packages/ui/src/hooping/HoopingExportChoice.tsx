// ui-hooping (K5): the export dialog's choice for designs with hoopings — one machine file per
// hooping (default) or the whole design in one file — and where the files go (a folder, or a USB
// stick on the desktop). Without hoopings, a design larger than the hoop gets "Split over several
// hoopings" next to the hoop check.

import { useEffect, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { Format } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { Segmented, Select } from '../components/common/controls';
import { listDrives, loadUsbTargets, usbMachineId, usbSupported, type UsbTarget } from '../library/usb';
import { shortFolder } from '../library/model';
import { designFitsHoop, splitOverHoopings, EMPTY_HOOPINGS } from './commands';
import type { ExportResult } from '../production/exports';
import { hoopingExportAvailable, hoopingExportBlocker, hoopingFileNames, runHoopingExport } from './export';
import { useHooping } from './state';

export interface HoopingExportChoice {
  /** The export button writes one file per hooping. */
  perHooping: boolean;
  /** Export (call from the dialog's button) in every format; null = refused or cancelled. */
  run(req: { formats: Format[]; stem: string; colorway: number | null }): Promise<ExportResult | null>;
  /** The dialog's section (null when there is nothing to choose). */
  node: ReactNode;
  /** Export is not possible now (i18n key), e.g. an area is not covered. */
  blocker: string | null;
}

export function useHoopingExportChoice(onClose: () => void, formats: Format[], stem: string): HoopingExportChoice {
  const { t } = useTranslation();
  const c = useController();
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  const fits = useApp(designFitsHoop);
  const hasObjects = useApp((s) => (s.design?.objects.length ?? 0) > 0);
  useHooping((s) => s.plan);
  const [mode, setMode] = useState<'each' | 'one'>('each');
  const [dest, setDest] = useState<string>('files');
  const [drives, setDrives] = useState<{ path: string; label: string }[]>([]);
  const [remembered, setRemembered] = useState<UsbTarget | null>(null);
  const usb = usbSupported(c);
  const available = hoopingExportAvailable(c) && hoopings.length > 0;

  useEffect(() => {
    if (!usb || !available) return;
    let off = false;
    void Promise.all([listDrives(c), loadUsbTargets(c)]).then(([d, targets]) => {
      if (off) return;
      setDrives(d);
      setRemembered(targets[usbMachineId(c)] ?? null);
    });
    return () => {
      off = true;
    };
  }, [c, usb, available]);

  const perHooping = available && mode === 'each';
  const blocker = perHooping ? hoopingExportBlocker(c) : null;

  const run = (req: { formats: Format[]; stem: string; colorway: number | null }) => {
    const drive = drives.find((d) => d.path === dest);
    const target = drive
      ? { kind: 'usb' as const, target: { drive: drive.path, label: drive.label, folder: remembered && remembered.drive === drive.path ? remembered.folder : '', format: req.formats[0] } }
      : { kind: 'files' as const };
    return runHoopingExport(c, { ...req, target });
  };

  let node: ReactNode = null;
  if (available) {
    // first file of the first format … last file of the last one
    const names = hoopingFileNames(stem, hoopings, formats[0] ?? 'dst');
    const lastNames = hoopingFileNames(stem, hoopings, formats.at(-1) ?? 'dst');
    node = (
      <div className="k-hooping-export" role="group" aria-label={t('hooping.export.title')}>
        <span className="k-field-label">{t('hooping.export.title')}</span>
        <Segmented<'each' | 'one'>
          ariaLabel={t('hooping.export.title')}
          value={mode}
          options={[
            { value: 'each', label: t('hooping.export.each', { count: hoopings.length }) },
            { value: 'one', label: t('hooping.export.one') },
          ]}
          onChange={setMode}
        />
        {perHooping && (
          <>
            <p className="k-field-hint">{t('hooping.export.names', { first: names[0], last: lastNames[lastNames.length - 1] })}</p>
            {usb && drives.length > 0 && (
              <div className="k-field">
                <div className="k-field-row">
                  <label className="k-field-label" htmlFor="k-hooping-dest">
                    {t('hooping.export.dest')}
                  </label>
                  <div className="k-field-control">
                    <Select
                      id="k-hooping-dest"
                      ariaLabel={t('hooping.export.dest')}
                      value={dest}
                      options={[{ value: 'files', label: t('hooping.export.destFiles') }, ...drives.map((d) => ({ value: d.path, label: t('hooping.export.destUsb', { drive: d.label || shortFolder(d.path) }) }))]}
                      onChange={setDest}
                    />
                  </div>
                </div>
              </div>
            )}
            {blocker && (
              <p className="k-field-error" role="alert">
                {t(blocker)}
              </p>
            )}
          </>
        )}
      </div>
    );
  } else if (hoopings.length === 0 && hasObjects && !fits) {
    node = (
      <div className="k-hooping-export suggest">
        <span>{t('hooping.design.tooBig')}</span>
        <button
          type="button"
          className="k-btn small"
          onClick={() => {
            onClose();
            void splitOverHoopings(c);
          }}
        >
          {t('hooping.actions.split')}
        </button>
      </div>
    );
  }
  return { perHooping, run, node, blocker };
}
