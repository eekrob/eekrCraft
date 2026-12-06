import {
  Activity, ArrowLeft, ArrowRight, BarChart3, Blocks, Check, ChevronLeft, ChevronRight,
  Coffee, Layers3, Package, Palette, Play, Sparkles,
} from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { useState } from 'react'
import { Action } from './JourneyControls'

const sampleDetails = {
  eekrLaunch: ['Локальная игра', 'Java 21'],
  eekrMods: ['Клиентский мод', '1.21.1'],
  eekrPacks: ['24 мода', 'Fabric'],
  eekrShaders: ['Освещение', 'Мягкие тени'],
  eekrResources: ['Текстуры', 'Порядок загрузки'],
  eekrRuntime: ['Автоуправляемый Runtime', 'x64'],
} as const

const slides = [
  { module: 'eekrLaunch', title: 'Игровые профили', copy: 'Выберите версию Minecraft и загрузчик в профиле. На странице «Играть» можно установить файлы и запустить игру.', icon: Play, sample: 'Vanilla · Minecraft 1.21.1', action: 'Показать параметры', result: 'Конфигурация Vanilla', note: 'Игровой профиль' },
  { module: 'eekrMods', title: 'Найдите свои моды', copy: 'В каталоге Modrinth можно искать модификации для версии Minecraft и загрузчика вашего профиля.', icon: Blocks, sample: 'Sodium · Fabric', action: 'Показать совместимость', result: 'Fabric · Minecraft 1.21.1', note: 'Каталог модов' },
  { module: 'eekrPacks', title: 'Сборки под рукой', copy: 'Сборки объединяют моды и настройки в отдельных профилях.', icon: Package, sample: 'Лесная экспедиция', action: 'Показать состав примера', result: 'Пример сборки с 24 модами', note: 'Управление сборками' },
  { module: 'eekrShaders', title: 'Новый взгляд на мир', copy: 'В каталоге шейдеров можно подобрать эффекты освещения для своего профиля.', icon: Sparkles, sample: 'Мягкий свет', action: 'Показать эффекты', result: 'Пример с мягкими тенями', note: 'Предпросмотр шейдеров' },
  { module: 'eekrResources', title: 'Детали меняют всё', copy: 'Ресурспаки меняют текстуры, а их порядок определяет, какой набор будет виден в игре.', icon: Layers3, sample: 'Чистые текстуры', action: 'Показать сведения', result: 'Пример набора текстур', note: 'Управление ресурспаками' },
  { module: 'eekrPerformance', title: 'Ресурсы под контролем', copy: 'Настройте память и режим работы под возможности компьютера.', icon: Activity, sample: 'Сбалансированный · 6 ГиБ', action: 'Показать пример нагрузки', result: 'Пример нагрузки · 4,2 ГиБ', note: 'Производительность' },
  { module: 'eekrRuntime', title: 'Подходящая Java', copy: 'Лаунчер ищет установленную Java и показывает, какая версия подходит профилю.', icon: Coffee, sample: 'Minecraft 1.21.1', action: 'Показать нужную версию', result: 'Для примера требуется Java 21', note: 'Игровое окружение' },
  { module: 'eekrAnalytics', title: 'История вашей игры', copy: 'После выхода из Minecraft игровое время появится в статистике профиля.', icon: BarChart3, sample: 'Игровое время', action: 'Показать пример', result: 'Пример профиля · 8,5 часа', note: 'Игровая статистика' },
  { module: 'eekrDesign', title: 'Клиент в вашем стиле', copy: 'Настройте акцент, живые обои и расположение блоков главного экрана.', icon: Palette, sample: 'Акцент интерфейса', action: 'Показать акцент', result: 'Предпросмотр лавандового', note: 'Персонализация' },
] as const

function PreviewDetails({ module, tested }: { module: typeof slides[number]['module']; tested: boolean }) {
  if (module === 'eekrAnalytics' || module === 'eekrPerformance') {
    return <div className="tour-bars" aria-hidden="true"><i /><i /><i /><i /><i /><i /></div>
  }
  if (module === 'eekrDesign') {
    return <div className="tour-swatches" aria-hidden="true" data-tested={tested}><i /><i /><i /><i /></div>
  }
  return <div className="tour-tags">{sampleDetails[module].map((detail) => <span key={detail}>{detail}</span>)}</div>
}

export function TourPage({ back, finish, reduced }: { back: () => void; finish: () => void; reduced: boolean }) {
  const [slide, setSlide] = useState(0)
  const [tried, setTried] = useState<string[]>([])
  const item = slides[slide]
  const Icon = item.icon
  const tested = tried.includes(item.module)
  const last = slide === slides.length - 1
  return <>
    <div className="journey-title-row">
      <div><h1 tabIndex={-1}>Знакомство с eekrCraft</h1><p>Посмотрите, что умеет клиент</p></div>
    </div>
    <AnimatePresence mode="wait" initial={false}>
      <motion.article className="tour-card" key={item.module} aria-label={item.module}
        initial={{ opacity: 0, x: reduced ? 0 : 14 }} animate={{ opacity: 1, x: 0 }}
        exit={{ opacity: 0, x: reduced ? 0 : -12 }} transition={{ duration: .19 }}>
        <div className="tour-copy">
          <span className="detail-icon"><Icon size={24} strokeWidth={1.65} /></span>
          <span className="category-name">{item.module}</span>
          <h2>{item.title}</h2><p>{item.copy}</p>
        </div>
        <div className={'tour-preview' + (tested ? ' tour-preview--tested' : '')} data-module={item.module}>
          <div className="tour-preview__top"><span><i /><i /><i /></span><small>{item.note} · демо</small></div>
          <div className="tour-preview__body">
            <Icon size={22} strokeWidth={1.7} />
            <strong>{item.sample}</strong>
            <PreviewDetails module={item.module} tested={tested} />
          </div>
          <Action tone={tested ? 'secondary' : 'primary'} icon={tested ? <Check size={15} /> : undefined}
            aria-pressed={tested} onClick={() => setTried(tested ? tried.filter((key) => key !== item.module) : [...tried, item.module])}>
            {tested ? 'Демо · ' + item.result : item.action}</Action>
        </div>
      </motion.article>
    </AnimatePresence>
    <div className="tour-navigation">
      <Action className="icon-action" aria-label="Предыдущий модуль" disabled={slide === 0} onClick={() => setSlide(slide - 1)} icon={<ChevronLeft size={18} />} />
      <div className="tour-dots" role="group" aria-label="Модули">
        {slides.map(({ module }, index) => <button key={module} type="button" className="tour-dot" aria-label={module}
          aria-current={index === slide ? 'step' : undefined} onClick={() => setSlide(index)} />)}
      </div>
      <span className="tour-count">{slide + 1} / {slides.length}</span>
      <Action className="icon-action" aria-label="Следующий модуль" disabled={last} onClick={() => setSlide(slide + 1)} icon={<ChevronRight size={18} />} />
    </div>
    <footer className="journey-actions">
      <Action icon={<ArrowLeft size={17} />} onClick={back}>Назад</Action>
      <div><Action tone="quiet" onClick={finish}>Пропустить презентацию</Action>
        <Action tone="primary" end={<ArrowRight size={17} />} onClick={last ? finish : () => setSlide(slide + 1)}>{last ? 'Завершить' : 'Далее'}</Action></div>
    </footer>
  </>
}
