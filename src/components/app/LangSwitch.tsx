import { LANGS } from "../../i18n/lang";
import { useI18n } from "../../i18n/I18nProvider";

export default function LangSwitch({ className = "" }: { className?: string }) {
  const { lang, setLang, t } = useI18n();

  return (
    <div
      role="group"
      aria-label={t("lang.switch")}
      className={`pointer-events-auto inline-flex items-center rounded-full border border-white/10 bg-black/45 px-1.5 py-0.5 text-[10px] font-light tracking-[0.16em] text-[#cfc4ff]/55 backdrop-blur-sm ${className}`}
      onClick={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
    >
      {LANGS.map((item, i) => (
        <span key={item.id} className="flex items-center">
          {i > 0 && <span className="px-0.5 text-white/20">|</span>}
          <button
            type="button"
            onClick={() => setLang(item.id)}
            className={`cursor-pointer rounded-full px-1.5 py-0.5 transition ${
              lang === item.id ? "text-[#ffd7ec]" : "hover:text-white"
            }`}
          >
            {item.label}
          </button>
        </span>
      ))}
    </div>
  );
}
