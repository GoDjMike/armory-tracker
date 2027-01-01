import React, { useEffect, useState } from "react";
import { Download, Loader2, Printer } from "lucide-react";
import { api, extractErrorMessage } from "../../lib/api";
import { Modal } from "./Modal";

interface BarcodePrintModalProps {
  open: boolean;
  onClose: () => void;
  assetIds: string[];
  title?: string;
}

export const BarcodePrintModal: React.FC<BarcodePrintModalProps> = ({
  open,
  onClose,
  assetIds,
  title = "Printable QR & Barcode Labels",
}) => {
  const [svgMarkup, setSvgMarkup] = useState<string>("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || assetIds.length === 0) return;
    let active = true;
    setLoading(true);
    setError(null);
    api
      .generateBarcodeLabelsSvg(assetIds)
      .then((svg) => {
        if (active) setSvgMarkup(svg);
      })
      .catch((err) => {
        if (active) setError(extractErrorMessage(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
      setSvgMarkup("");
    };
  }, [open, assetIds]);

  const handleDownloadSvg = () => {
    if (!svgMarkup) return;
    const blob = new Blob([svgMarkup], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `armory-labels-${assetIds.length}.svg`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      subtitle={`Generated ${assetIds.length} high-contrast Code-128 & QR label${assetIds.length === 1 ? "" : "s"} ready for thermal or sheet printers.`}
      size="xl"
      footer={
        <>
          <button type="button" className="btn-secondary" onClick={onClose}>
            Close
          </button>
          <button
            type="button"
            className="btn-secondary"
            disabled={!svgMarkup}
            onClick={handleDownloadSvg}
          >
            <Download className="h-4 w-4" />
            Save SVG File
          </button>
          <button
            type="button"
            className="btn-primary"
            disabled={!svgMarkup}
            onClick={() => window.print()}
          >
            <Printer className="h-4 w-4" />
            Print Labels Now
          </button>
        </>
      }
    >
      {loading && (
        <div className="flex flex-col items-center justify-center py-12 text-slate-500">
          <Loader2 className="h-8 w-8 animate-spin text-mo-navy dark:text-teal-300" />
          <p className="mt-3 text-sm font-medium">Generating crisp barcode & QR labels...</p>
        </div>
      )}
      {error && (
        <div className="rounded-lg border border-red-300 bg-red-50 p-4 text-sm text-red-800 dark:border-red-800 dark:bg-red-950/60 dark:text-red-200">
          {error}
        </div>
      )}
      {!loading && !error && svgMarkup && (
        <div
          id="printable-barcode-area"
          className="overflow-auto rounded-lg border border-slate-200 bg-white p-4 text-center shadow-inner"
          dangerouslySetInnerHTML={{ __html: svgMarkup }}
        />
      )}
    </Modal>
  );
};
