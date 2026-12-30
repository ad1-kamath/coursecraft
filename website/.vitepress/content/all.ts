import type { LocaleKey } from '../site'
import { en, type Content } from './en'
import { en as enFeatures, type Features } from './features/en'
import { es } from './es'
import { es as esFeatures } from './features/es'
import { fr } from './fr'
import { fr as frFeatures } from './features/fr'
import { de } from './de'
import { de as deFeatures } from './features/de'
import { it } from './it'
import { it as itFeatures } from './features/it'
import { pt } from './pt'
import { pt as ptFeatures } from './features/pt'
import { ru } from './ru'
import { ru as ruFeatures } from './features/ru'
import { zh } from './zh'
import { zh as zhFeatures } from './features/zh'
import { ja } from './ja'
import { ja as jaFeatures } from './features/ja'
import { ko } from './ko'
import { ko as koFeatures } from './features/ko'

/** Every language. Read by the build only, so no page loads them all. */
export const texts: Record<LocaleKey, { site: Content; features: Features }> = {
  root: { site: en, features: enFeatures },
  es: { site: es, features: esFeatures },
  fr: { site: fr, features: frFeatures },
  de: { site: de, features: deFeatures },
  it: { site: it, features: itFeatures },
  pt: { site: pt, features: ptFeatures },
  ru: { site: ru, features: ruFeatures },
  zh: { site: zh, features: zhFeatures },
  ja: { site: ja, features: jaFeatures },
  ko: { site: ko, features: koFeatures },
}
