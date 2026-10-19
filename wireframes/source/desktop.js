// Complete macOS v1 scenarios. Shared primitives and the original compact
// workspace live in compact.js; this module owns desktop forms and states.
function buildDesktopV1() {
  const page = name => pages[name] || (pages[name] = Object.assign(figma.createPage(), {name}));
  const statePage = '06 · Состояния и меню';
  const qaPage = '07 · Тема и размеры';
  const flowPage = '08 · Карта сценариев';
  [statePage, qaPage, flowPage].forEach(page);
  const art = name => figma.root.children.flatMap(p => p.children).find(n => n.name === name);
  const words = n => n.findAll(c => c.type === 'TEXT');
  function replace(name, render) {
    const old = art(name), parent = old.parent, index = parent.children.indexOf(old);
    boards.splice(boards.findIndex(b => b.id === old.id), 1);
    old.remove();
    const fresh = render();
    parent.insertChild(index, fresh);
    return fresh;
  }
  function caption(p, s, x, y, w, color = 'muted', h = 40) {
    return text(p, s, x, y, w, 13, color, 400, h);
  }
  function heading(p, s, x, y, w) { return text(p, s, x, y, w, 16, 'fg', 500, 24); }
  function secret(p, value, x, y, w, copy = true) {
    const f = inputFrame(p, 'Secret / masked', x, y, w);
    text(f, value, 10, 6, w - (copy ? 88 : 48), 13);
    ib(f, 'eye', w - (copy ? 76 : 36), 0).name = 'Icon button / Раскрыть значение';
    if (copy) ib(f, 'copy', w - 36, 0).name = 'Icon button / Копировать вариант';
    return f;
  }
  function check(p, label, x, y, w, on = false) {
    const n = box(p, 'Checkbox / ' + label + ' / ' + (on ? 'checked' : 'unchecked'), x, y, w, 32, '');
    const mark = box(n, 'Checkbox mark', 0, 8, 16, 16, on ? 'selected' : 'bg', 3, true);
    if (on) icon(mark, 'check', 0, 0);
    text(n, label, 28, 6, w - 28, 13);
    return n;
  }
  function multiline(p, label, value, x, y, w, h = 76) {
    text(p, label, x, y + 6, UI.label, 13, 'muted');
    const n = inputFrame(p, label, x + 160, y, w - 160, h);
    text(n, value, 10, 8, n.width - 20, 13, 'fg', 400, h - 16);
    return n;
  }
  function fileField(p, label, value, x, y, w) {
    field(p, label, value, x, y, w - 116);
    button(p, 'Выбрать…', x + w - 104, y, 104);
  }
  function footer(p, action, {kind = 'primary', cancel = 'Отмена', width = 160} = {}) {
    const y = p.height - 64;
    rule(p, 0, y - 16, p.width);
    button(p, cancel, p.width - width - 140, y, 104);
    return button(p, action, p.width - width - 24, y, width, kind);
  }
  function modal(name, title, h = 480, w = 680) {
    const p = board('03 · Диалоги', 'Dialog / ' + name, w, h);
    heading(p, title, 24, 22, w - 100);
    ib(p, 'x', w - 56, 16).name = 'Icon button / Закрыть диалог';
    return p;
  }
  function notice(p, name, message, x, y, w, {tone = 'warning', action, h = 68} = {}) {
    const n = box(p, 'Notice / ' + name, x, y, w, h, 'panel', 4, true);
    box(n, 'State marker', 0, 0, 3, h, tone);
    caption(n, message, 16, 12, w - (action ? 204 : 32), tone, h - 24);
    if (action) button(n, action, w - 184, (h - 32) / 2, 168);
    return n;
  }
  function progress(p, label, x, y, w, fraction = 0.6) {
    caption(p, label, x, y, w, 'muted', 22);
    box(p, 'Progress track', x, y + 32, w, 3, 'border', 1);
    box(p, 'Progress value', x, y + 32, w * fraction, 3, 'muted', 1);
  }
  function table(p, name, x, y, w, columns, rows, {selected = 0, rowHeight = 48} = {}) {
    const n = box(p, 'Table / ' + name, x, y, w, 38 + rows.length * rowHeight, '');
    let xx = 16;
    columns.forEach(([label, width]) => { text(n, label, xx, 10, width - 24, 12, 'muted'); xx += width; });
    rule(n, 0, 37, w);
    rows.forEach((values, i) => {
      const yy = 38 + i * rowHeight;
      box(n, 'Row / ' + values[0], 0, yy, w, rowHeight, i === selected ? 'selected' : i % 2 ? 'panel' : 'bg');
      let dx = 16;
      values.forEach((value, j) => { text(n, value, dx, yy + 14, columns[j][1] - 24, 13, j ? 'muted' : 'fg', j ? 400 : 500, rowHeight - 20); dx += columns[j][1]; });
      rule(n, 0, yy + rowHeight - 1, w);
    });
    return n;
  }
  function sheet(name, title, subtitle, h = 1000) {
    const p = board(statePage, name, 1320, h);
    heading(p, title, 24, 24, 1240);
    caption(p, subtitle, 24, 60, 1240);
    return p;
  }
  function sample(p, title, x, y, w, h) {
    text(p, title, x, y, w, 12, 'muted', 500);
    return box(p, 'Component / ' + title, x, y + 28, w, h, 'bg', 4, true);
  }
  function menu(p, title, x, y, w, items) {
    const n = sample(p, title, x, y, w, items.length * 34 + 16);
    items.forEach((item, i) => {
      const [label, shortcut = '', state = ''] = Array.isArray(item) ? item : [item];
      const yy = 8 + i * 34;
      if (state === 'selected') box(n, 'Selected menu item', 4, yy, w - 8, 32, 'selected', 3);
      text(n, label, 12, yy + 6, w - (shortcut ? 92 : 24), 13, state === 'danger' ? 'danger' : state === 'disabled' ? 'dim' : 'fg');
      if (shortcut) text(n, shortcut, w - 84, yy + 6, 72, 12, 'muted').textAlignHorizontal = 'RIGHT';
    });
    return n;
  }
  function status(p, value, color = 'muted') {
    const n = words(p).find(n => n.characters === 'Синхронизировано');
    if (n) { n.characters = value; n.name = 'Sync state / ' + value; fill(n, color); n.x = p.width - 390; n.resize(350, 20); }
  }

  replace('Dialog / create', () => {
    const p = modal('create', 'Создать базу', 680, 720);
    field(p, 'Название', 'Рабочая', 24, 76, 672);
    multiline(p, 'Описание', 'Личные проекты и рабочие сервисы', 24, 124, 672, 64);
    field(p, 'Мастер-пароль', '••••••••••••••••', 24, 204, 672, {secret:true});
    caption(p, 'Качество: высокое', 184, 244, 460, 'success', 22);
    field(p, 'Повтор пароля', '••••••••••••••••', 24, 278, 672, {secret:true});
    caption(p, 'Целевое время\nподготовки ключа', 24, 328, 144, 'muted', 44);
    const f = inputFrame(p, 'KDF target / 0.5–5 seconds', 184, 328, 512); text(f, '1 секунда', 10, 6, 470, 13);
    caption(p, 'Бюджет калибровки: 0,5–5 с. На другом устройстве\nподготовка ключа может занять больше времени.', 184, 372, 512, 'muted', 48);
    caption(p, 'Рабочая копия создаётся во внутреннем хранилище.', 184, 444, 512);
    caption(p, 'Без мастер-пароля и работающей биометрии\nвосстановить доступ к данным невозможно.', 184, 500, 512, 'muted', 48);
    footer(p, 'Создать'); return p;
  });
  replace('macOS / unlock', () => {
    const p = shell('macOS / unlock');
    icon(p, 'lock-keyhole', 408, 192); heading(p, 'Рабочая.taypeer', 440, 186, 480);
    caption(p, 'Внутренняя рабочая копия · профиль Taypeer', 408, 226, 536, 'muted', 24);
    field(p, 'Мастер-пароль', '••••••••••••', 408, 284, 536, {secret:true});
    caption(p, 'Подготовка ключа при последнем входе: 1,2 с', 568, 328, 376, 'muted', 40);
    button(p, 'Назад', 408, 398, 104);
    button(p, 'Touch ID', 528, 398, 128, 'default', false, 'fingerprint');
    button(p, 'Разблокировать', 744, 398, 200, 'primary');
    notice(p, 'received while locked', 'Изменения получены. Разблокируйте БД,\nчтобы применить их.', 408, 470, 536);
    status(p, 'Получено · требуется вход'); return p;
  });
  // Match the pinned Kit Settings/SettingGroup layout; custom fields keep the
  // product's explicit commit rules instead of adopting per-keystroke setters.
  function settingRow(parent, item, y) {
    const h=item.height||(item.description?48:32);
    const row=box(parent,'Setting item / '+item.label,16,y,parent.width-32,h,'');
    const isDropdown=!item.type||item.type==='dropdown';
    const width=Math.min(row.width*0.62,item.width||(item.type==='switch'?32:item.type==='input'?320:Math.max(96,item.value.length*8+(isDropdown?56:48))));
    const x=row.width-width;
    text(row,item.label,0,item.description?1:6,x-24,14,'fg',400,20);
    if(item.description)caption(row,item.description,0,24,x-24,'muted',24);
    if(item.type==='switch') {
      const sw=box(row,'SettingField / switch / '+item.label,x,(h-18)/2,32,18,'primary',9);
      box(sw,'Thumb',17,3,12,12,'onPrimary',6);
    } else if(item.type==='readonly') {
      text(row,item.value,x,6,width,14,'fg',400,h-12);
    } else if(item.type==='input') {
      const input=inputFrame(row,item.label,x,(h-32)/2,width);
      text(input,item.value,10,6,width-20,14);
    } else {
      const control=button(row,item.value,x,(h-32)/2,width);
      control.name='SettingField / '+(item.type||'dropdown')+' / '+item.label;
      const label=control.children.find(n=>n.type==='TEXT');label.fontSize=14;
      if(isDropdown) {
        label.resize(width-44,20);icon(control,'chevron-down',width-26,8);
      }
    }
    return h;
  }
  function settingGroup(parent,title,y,items) {
    const cardHeight=32+items.reduce((sum,item)=>sum+(item.height||(item.description?48:32)),0)+16*(items.length-1);
    const group=box(parent,'Setting group / '+title,16,y,parent.width-32,32+cardHeight,'');
    text(group,title,0,0,group.width,14,'muted',400,20);
    const card=box(group,'GroupBox / Outline',0,32,group.width,cardHeight,'',4,true);
    let yy=16;for(const item of items)yy+=settingRow(card,item,yy)+16;
    return group;
  }
  function settingsAccessItems() {
    return [
      {label:'Роль этого устройства',value:'Управляющее',type:'readonly'},
      {label:'Управляющее устройство',value:'MacBook Pro',type:'readonly'},
      {label:'Доверенные устройства',value:'Открыть устройства',type:'action',width:208},
    ];
  }
  function settingsFileItems() {
    return [
      {label:'Рабочая копия',value:'~/Library/Application Support/Taypeer/Рабочая.taypeer',type:'readonly',width:600,height:56},
      {label:'Размер файла',value:'2,4 МБ',type:'readonly'},
      {label:'Режим доступа',value:'Чтение и запись',type:'readonly'},
      {label:'Перенос рабочего файла',value:'Перенести',type:'action',width:128},
    ];
  }
  function settingsDataItems() {
    return [
      {label:'История БД',value:'Открыть историю БД',type:'action',width:216},
      {label:'Корзина',value:'Открыть корзину',type:'action',width:184},
      {label:'Локальные черновики',value:'Открыть черновики',type:'action',width:208},
      {label:'Отложенные правки',value:'Открыть отложенные правки',type:'action',width:272},
    ];
  }
  function settingsScreen(name,{database=false,locked=false}={}) {
    const p=shell('macOS / '+name);
    if(locked) {
      p.children.filter(n=>n.name==='StatusBar'||n.y>=790).forEach(n=>n.remove());
    }
    const region=box(p,database?'Settings database content':locked?'Settings public content':'Settings content',0,35,p.width,locked?784:757,'bg');
    const sidebar=box(region,'Sidebar / settings',0,0,250,region.height,'panel');
    rule(sidebar,249,0,1,sidebar.height);
    const search=box(sidebar,'Settings search',12,12,226,32,'bg',4,true);
    icon(search,'search',10,8);text(search,'Поиск настроек',34,6,180,14,'muted');
    const groups=database?['Сведения о БД','Защита','Лимиты вложений','Устройства и доступ','Рабочий файл','Данные']:locked?['Внешний вид']:['Устройство','Внешний вид','Защита','Соединение'];
    let yy=56;
    for(const [title,key,active] of [['Устройство','monitor',!database],...locked?[]:[['База данных','database',database]]]) {
      const item=box(sidebar,'Settings navigation / '+title,8,yy,234,32,active?'selected':'',4);
      icon(item,key,10,8);text(item,title,36,6,168,14);
      if(active)icon(item,'chevron-down',210,8);else icon(item,'chevron-right',210,8);
      yy+=36;
      if(active)for(const title of groups){text(sidebar,title,44,yy+6,190,14,'muted');yy+=32;}
    }
    const title=database?'База данных':'Устройство';
    const page=box(region,'Setting page / '+title,250,0,region.width-250,region.height,'bg');
    heading(page,title,16,16,page.width-32);
    caption(page,database?'Рабочая.taypeer · управляющее устройство: MacBook Pro':locked?'Параметры БД доступны после разблокировки.':'Настройки этого устройства',16,48,page.width-32,'muted',20);
    rule(page,0,81,page.width);
    const viewport=box(page,'Settings / scroll viewport',0,82,page.width,page.height-82,'');viewport.clipsContent=true;
    const content=box(viewport,'Settings / scroll content',0,0,viewport.width,viewport.height,'');
    let y=16;
    function group(title,items){const g=settingGroup(content,title,y,items);y+=g.height+32;return g;}
    if(database) {
      const info=box(content,'Setting group / Сведения о БД',16,y,content.width-32,252,'');
      text(info,'Сведения о БД',0,0,info.width,14,'muted');
      const card=box(info,'GroupBox / Outline',0,32,info.width,220,'',4,true);
      field(card,'Название','Рабочая',16,16,card.width-32);
      multiline(card,'Описание','Личные проекты и рабочие сервисы',16,64,card.width-32,64);
      button(card,'Отмена',card.width-256,164,104);button(card,'Сохранить',card.width-140,164,124);
      y+=info.height+32;
      group('Защита',[
        {label:'Мастер-пароль',value:'Изменить мастер-пароль',type:'action',width:232},
        {label:'Параметры защиты',value:'Открыть параметры защиты',type:'action',width:256},
      ]);
      const limits=box(content,'Setting group / Лимиты вложений',16,y,content.width-32,248,'');
      text(limits,'Лимиты вложений',0,0,limits.width,14,'muted');
      const cardLimits=box(limits,'GroupBox / Outline',0,32,limits.width,216,'',4,true);
      field(cardLimits,'Одно вложение','10 МиБ',16,16,cardLimits.width-32);
      field(cardLimits,'Все вложения','100 МиБ',16,64,cardLimits.width-32);
      caption(cardLimits,'Максимум: 100 МиБ на файл и 1 ГиБ на БД.',176,110,cardLimits.width-192,'muted',24);
      button(cardLimits,'Применить лимиты',cardLimits.width-220,160,204,'primary');
      y+=limits.height+32;
      group('Устройства и доступ',settingsAccessItems());
      group('Рабочий файл',settingsFileItems());
      group('Данные',settingsDataItems());
      caption(content,'Формат обновляется автоматически управляющим устройством.',16,y,content.width-32,'muted',24);y+=40;
    } else if(locked) {
      group('Внешний вид',[
        {label:'Язык',value:'Русский'},
        {label:'Тема',value:'Системная'},
      ]);
    } else {
      group('Устройство',[{label:'Имя устройства',value:'MacBook Pro',type:'input'}]);
      group('Внешний вид',[
        {label:'Язык',value:'Русский'},
        {label:'Тема',value:'Системная'},
        {label:'Размер текста',value:'16'},
      ]);
      group('Защита',[
        {label:'Автоблокировка',value:'Через 5 минут'},
        {label:'Очистка буфера',value:'Через 30 секунд'},
        {label:'Touch ID',value:'',type:'switch',description:'Рабочая.taypeer · только этот Mac'},
      ]);
      group('Соединение',[{label:'Relay',value:'Общие relay',description:'Пересылка трафика между доступными устройствами',width:176}]);
    }
    content.resize(content.width,Math.max(viewport.height,y));
    if(content.height>viewport.height) {
      box(page,'Scrollbar / track',page.width-7,86,4,viewport.height-8,'border',2);
      box(page,'Scrollbar / thumb',page.width-7,86,4,(viewport.height-8)*viewport.height/content.height,'muted',2);
    }
    return p;
  }
  replace('macOS / settings',()=>settingsScreen('settings'));
  settingsScreen('settings-database',{database:true});
  settingsScreen('settings-locked',{locked:true});

  buildLocalScenarios();
  buildTrustScenarios();
  buildTransferScenarios();
  buildComponentSheets();
  buildKitSamples();
  // Utility bodies retain their spacing below the shorter native titlebar.
  // StatusBar and its hairline stay pinned to the bottom of the window.
  for(const p of pages['01 · macOS'].children)if(p.children?.some(n=>n.name==='Toolbar boundary')) {
    for(const n of p.children)if((n.y>=80&&n.y<p.height-28)||(n.name.startsWith('Button / ')&&n.y===51))n.y-=10;
  }
  // Named content regions retain the screen geometry and expose stable targets
  // for captures of the real product form/panel builders.
  function contentRegion(source,name,x,y,w,h) {
    const p=art(source);
    const nodes=p.children.filter(n=>n.x>=x&&n.y>=y&&n.x+n.width<=x+w&&n.y+n.height<=y+h);
    const region=box(p,name,x,y,w,h,'');
    for(const node of nodes){const xx=node.x-x,yy=node.y-y;region.appendChild(node);node.x=xx;node.y=yy;}
    return region;
  }
  contentRegion('Dialog / create','Database form',0,76,720,472);
  contentRegion('Dialog / group','Group form',0,80,680,288);
  contentRegion('Dialog / invite','Invitation content',24,88,696,244);
  // The generator already has no title or dialog chrome; its full builder
  // includes the close/use footer and the 24 px internal inset.
  contentRegion('Dialog / generator','Generator content',0,0,560,440);
  contentRegion('Dialog / passphrase','Passphrase content',0,0,744,438);
  contentRegion('macOS / receive','Receive content',352,152,640,400);
  buildReviewVariants();
  buildFlowMap();
  // Desktop commands do not append an ellipsis; readable layer names stay stable.
  for(const p of Object.values(pages))if(!p.name.includes('Android')) {
    for(const n of p.findAll(n=>n.type==='TEXT')) n.characters=n.characters.replace(/…(?=$|\n)/g,'');
  }
  arrangePages();

  // Scenario builders follow; their local helpers stay inside this module.
  function duplicate(source, name, destination) {
    const n = art(source).clone();
    page(destination).appendChild(n); n.name = name;
    boards.push({id:n.id, name, page:destination});
    return n;
  }
  function confirm(name, title, summary, action, {danger = false, detail = '', h = 330} = {}) {
    const p = modal(name, title, h);
    caption(p, summary, 24, 80, p.width - 48, 'fg', 64);
    if (detail) caption(p, detail, 24, 156, p.width - 48, 'muted', 76);
    footer(p, action, {kind:danger ? 'danger' : 'primary', width:208});
    return p;
  }
  function buildKitSamples() {
    const kit=art('System / components');kit.resize(1320,3070);
    heading(kit,'GPUI Kit · составные компоненты',24,1576,1272);
    caption(kit,'Образцы для будущей реализации · Kit 0.6.0 · семантическая тема Taypeer',24,1612,1272);
    const form=sample(kit,'Form / Field · самостоятельная форма',24,1664,614,232);
    field(form,'Название','Рабочая',16,20,582).name='Input / standalone / Form title / rest';
    multiline(form,'Описание','Личные проекты и сервисы',16,68,582,64);
    button(form,'Отмена',354,180,104);button(form,'Сохранить',470,180,128);
    figma.createComponentFromNode(form);
    const description=sample(kit,'DescriptionList / DescriptionItem · свойства',662,1664,614,232);
    const grid=box(description,'DescriptionList / bordered',16,16,582,192,'',4,true);grid.clipsContent=true;
    for(const [i,label,value] of [[0,'Формат','.taypeer'],[1,'Размер','2,4 МБ'],[2,'Роль','Управляющее устройство'],[3,'Устройства','3 доверенных устройства']]) {
      box(grid,'DescriptionItem / label',0,i*48,144,48,'panel');
      text(grid,label,16,14+i*48,112,14,'muted');
      text(grid,value,160,14+i*48,406,14);
      if(i<3)rule(grid,0,47+i*48,582);
    }
    rule(grid,143,0,1,192);
    figma.createComponentFromNode(description);
    const group=sample(kit,'GroupBox / Outline · заголовок над карточкой',24,1992,614,192);
    settingGroup(group,'Внешний вид',16,[{label:'Тема',value:'Системная'},{label:'Размер текста',value:'16'}]);
    figma.createComponentFromNode(group);
    const item=sample(kit,'SettingItem / SettingField · локальный параметр',662,1992,614,192);
    settingGroup(item,'Защита',16,[{label:'Очистка буфера',value:'Через 30 секунд'},{label:'Touch ID',value:'',type:'switch'}]);
    figma.createComponentFromNode(item);
    heading(kit,'Уже используются в приложении',24,2260,1272);
    caption(kit,'Tree · DataTable · Resizable · TabBar · Button · Input · Select · Slider · Checkbox\nDialog · Menu · ColorPicker · Notification',24,2300,1272,'muted',52);
    caption(kit,'Продуктовые композиции и правила сохранения остаются у Taypeer. Карта замен и ограничения: README.md.',24,2390,1272,'muted',40);
    for(const [mode,x] of [['Palette',24],['HSLA',662]]) {
      const picker=sample(kit,'ColorPicker / '+mode+' · выбранный цвет',x,2496,614,478);
      text(picker,'Цвет текста',16,18,144,13,'muted');
      colorPickerTrigger(picker,'Цвет текста','#E6E6E6',176,12);
      colorPickerPopover(picker,176,48,mode);
      figma.createComponentFromNode(picker);
    }
  }
  function colorPickerPopover(parent,x,y,mode='Palette') {
    // gpui-kit 21f6ce6 crates/component/src/color_picker.rs + theme/default-colors.json.
    // Selected value initializes preview, so the native optional HEX footer is visible.
    const palette=mode==='Palette',n=box(parent,'ColorPicker / popover / '+mode,x,y,288,palette?378:273,'raised',4,true);
    const tabs=box(n,'ColorPicker / mode tabs',14,14,260,32,'chrome',4);
    box(tabs,'ColorPicker / selected mode',2+(palette?0:129),2,127,28,'bg',3);
    text(tabs,'Palette',10,6,109,14,palette?'fg':'muted');
    text(tabs,'HSLA',139,6,109,14,palette?'muted':'fg');
    if(palette) {
      const featured=['#f87171','#fca5a5','#60a5fa','#93c5fd','#4ade80','#86efac','#facc15','#fde047','#22d3ee','#67e8f9','#c084fc','#d8b4fe'];
      const colors=box(n,'ColorPicker / featured colors',14,58,260,20,'');
      featured.forEach((color,i)=>box(colors,'ColorPicker / featured / '+color,i*22,0,18,20,color,0,true));
      rule(n,14,90,260);
      const families=[
        ['stone','#0c0a09 #1c1917 #292524 #44403c #57534e #78716c #a8a29e #d6d3d1 #e7e5e4 #f5f5f4 #fafaf9'],
        ['red','#450a0a #7f1d1d #991b1b #b91c1c #dc2626 #ef4444 #f87171 #fca5a5 #fecaca #fee2e2 #fef2f2'],
        ['orange','#431407 #7c2d12 #9a3412 #c2410c #ea580c #f97316 #fb923c #fdba74 #fed7aa #ffedd5 #fff7ed'],
        ['yellow','#422006 #713f12 #854d0e #a16207 #ca8a04 #eab308 #facc15 #fde047 #fef08a #fef9c3 #fefce8'],
        ['green','#052e16 #14532d #166534 #15803d #16a34a #22c55e #4ade80 #86efac #bbf7d0 #dcfce7 #f0fdf4'],
        ['cyan','#083344 #164e63 #155e75 #0e7490 #0891b2 #06b6d4 #22d3ee #67e8f9 #a5f3fc #cffafe #ecfeff'],
        ['blue','#172554 #1e3a8a #1e40af #1d4ed8 #2563eb #3b82f6 #60a5fa #93c5fd #bfdbfe #dbeafe #eff6ff'],
        ['purple','#3b0764 #581c87 #6b21a8 #7e22ce #9333ea #a855f7 #c084fc #d8b4fe #e9d5ff #f3e8ff #faf5ff'],
        ['pink','#500724 #831843 #9d174d #be185d #db2777 #ec4899 #f472b6 #f9a8d4 #fbcfe8 #fce7f3 #fdf2f8'],
      ];
      const grid=box(n,'ColorPicker / palette grid',14,103,260,212,'');
      families.forEach(([family,values],row)=>values.split(' ').forEach((color,col)=>box(grid,'ColorPicker / '+family+' / '+color,col*24,row*24,20,20,color,0,true)));
    } else {
      function hsl(h,s,l) {
        const a=s*Math.min(l,1-l),f=k=>l-a*Math.max(-1,Math.min((k+h*12)%12-3,9-(k+h*12)%12,1));
        return '#'+[0,8,4].map(k=>Math.round(f(k)*255).toString(16).padStart(2,'0')).join('');
      }
      for(const [row,label,value,fraction] of [[0,'Hue','0',0],[1,'Saturation','0',0],[2,'Lightness','90',0.902],[3,'Alpha','100',1]]) {
        const yy=58+row*40;
        text(n,label,14,yy+6,64,12,'muted');
        const track=box(n,'ColorPicker / '+label+' slider',86,yy+11,128,10,'',0);
        for(let i=0;i<96;i++) {
          const t=i/95,color=row===0?hsl(t,1,0.5):row===1?hsl(0,t,0.902):row===2?hsl(0,1,t):'#E6E6E6';
          const stripe=box(track,'ColorPicker / gradient step',i*128/96,0,128/96+0.01,10,color);
          if(row===3)stripe.opacity=t;
        }
        box(n,'ColorPicker / '+label+' thumb',86+fraction*116,yy+10,12,12,'fg',6,true);
        text(n,value,222,yy+6,52,12,'muted').textAlignHorizontal='RIGHT';
      }
    }
    const footerY=palette?340:235;
    rule(n,14,footerY-13,260);
    const footer=box(n,'ColorPicker / preview and hex',14,footerY,260,24,'');
    box(footer,'ColorPicker / preview swatch',0,2,20,20,'#E6E6E6',4,true);
    const hex=box(footer,'ColorPicker / HEX input',28,0,232,24,'chrome',4,true);
    text(hex,'#E6E6E6',10,2,212,13);
    return n;
  }
  function buildLocalScenarios() {
    const fresh = duplicate('macOS / edit', 'macOS / new-entry', '01 · macOS');
    const freshEditor=fresh.children.find(n=>n.name==='Editor');
    words(freshEditor).filter(n => n.characters === 'GitHub').forEach(n => {n.characters = n.parent.name === 'Editor' ? 'Новая запись' : '';});
    fresh.findAll(n => n.name.startsWith('Input / row /')).forEach(n => {
      n.children.filter(c => c.type === 'TEXT').forEach(c => {c.characters = n.name.includes('Срок действия') ? 'Бессрочно' : '';});
    });
    const group = modal('group', 'Создать группу', 450);
    field(group, 'Название', 'Сервисы', 24, 80, 632);
    field(group, 'Родитель', 'Работа', 24, 128, 632, {select:true});
    multiline(group, 'Описание', 'Сервисы для работы', 24, 176, 632, 64);
    text(group, 'Иконка', 24, 268, 144, 13, 'muted');
    button(group, 'Выбрать иконку', 184, 262, 216, 'default', false, 'folder');
    button(group, 'Загрузить по URL', 412, 262, 244).name='Action / group / image-url';
    caption(group, 'Поля, родитель и значок сохраняются одной кнопкой.\nМожно выбрать верхний уровень; своё поддерево недоступно.', 184, 310, 472, 'muted', 56);
    group.findAll(n=>n.name==='Icon button / Закрыть диалог').forEach(n=>n.remove());
    footer(group,'Сохранить',{kind:'default',width:136});
    const unsaved=modal('unsaved','Сохранить изменения?',280);
    caption(unsaved,'Изменения ещё не сохранены в базе данных.',24,84,632);
    rule(unsaved,0,200,680);button(unsaved,'Остаться',192,216,112);button(unsaved,'Не сохранять',316,216,164);button(unsaved,'Сохранить',492,216,164,'default');
    const move = modal('move-entry', 'Переместить запись', 476);
    caption(move, 'GitHub · Рабочая / Работа', 24, 72, 632);
    table(move, 'destination', 24, 124, 632, [['Группа назначения',632]], [['Работа'],['    Сервисы'],['    Инфраструктура'],['Личное']], {selected:3});
    footer(move, 'Переместить');
    const moveGroup = modal('move-group','Переместить группу',442);
    caption(moveGroup,'Сервисы · перемещение всего поддерева',24,78,632,'fg');
    field(moveGroup,'Родитель','Работа',24,132,632,{select:true});
    field(moveGroup,'Положение','Перед «Инфраструктура»',24,186,632,{select:true});
    caption(moveGroup,'Можно выбрать верхний уровень. Перемещение внутрь\nсвоего поддерева недоступно.',24,254,632,'muted',56);
    footer(moveGroup,'Переместить');

    const moveDatabase=modal('move-database','Перенести рабочий файл',400,744);
    text(moveDatabase,'Текущее место',24,84,144,13,'muted');
    caption(moveDatabase,'~/Library/Application Support/Taypeer/\nРабочая.taypeer',184,84,536,'fg',48);
    fileField(moveDatabase,'Новое место','~/Documents/Taypeer/Рабочая.taypeer',24,164,696);
    caption(moveDatabase,'Дальнейшие сохранения будут использовать новое место.\nПри ошибке прежняя рабочая копия остаётся активной.',24,236,696,'muted',52);
    footer(moveDatabase,'Перенести',{kind:'default',width:184});

    const trash = utility('trash', 'Корзина');
    button(trash, 'Очистить корзину…', 1056, 51, 232, 'danger');
    table(trash, 'trash', 249, 118, 1039, [['Название',310],['Исходная группа',310],['Удалено',230],['Состояние',189]], [
      ['Старые проекты','Рабочая','Сегодня, 10:15','Группа · 4 записи'],
      ['GitHub','Работа / Сервисы','Вчера, 18:32','Есть альтернативы'],
      ['Wi-Fi','Личное','12 сентября','Запись']
    ]);
    heading(trash, 'Старые проекты', 249, 352, 960);
    caption(trash, 'Группа и её содержимое будут восстановлены вместе.', 249, 394, 960);
    button(trash, 'Восстановить…', 249, 452, 208, 'primary');
    button(trash, 'Удалить навсегда…', 473, 452, 216, 'danger');
    caption(trash, 'Группа перемещена в корзину.', 249, 650, 960);
    button(trash, 'Отменить удаление', 249, 700, 224);
    confirm('purge-trash', 'Очистить корзину?', 'Будут удалены 1 группа и 6 записей.', 'Очистить корзину', {danger:true, detail:'Данные перестанут быть доступны в рабочей БД.\nВ старых файлах, резервных копиях и на других устройствах\nмогут сохраниться прежние данные.', h:370});
    const destination = modal('restore-destination', 'Восстановить запись', 450);
    caption(destination, 'GitHub · исходная группа «Сервисы» отсутствует.', 24, 76, 632, 'fg');
    field(destination, 'Группа', 'Работа', 24, 144, 632, {select:true});
    button(destination, 'Создать группу…', 184, 202, 224);
    caption(destination, 'Выберите существующую группу или создайте новую.', 24, 260, 632);
    footer(destination, 'Восстановить');

    const comparison = utility('history-compare', 'История · GitHub');
    button(comparison, 'К записи', 1156, 51, 132);
    caption(comparison, '2026-09-06 18:32:00.000 UTC', 249, 120, 1039);
    table(comparison, 'revision comparison', 249, 168, 1039, [['Поле',184],['Выбранная версия',424],['Текущая версия',431]], [
      ['Название','GitHub','GitHub'],['Логин','valentin','valentin.dev'],
      ['URL','https://github.com','https://github.com'],['Теги','работа','работа, разработка']
    ], {selected:-1});
    text(comparison, 'Пароль', 265, 430, 160, 13, 'muted');
    secret(comparison, '••••••••••••', 449, 424, 388);
    secret(comparison, '••••••••••••••••', 873, 424, 391);
    text(comparison, 'Атрибуты', 265, 490, 160, 13, 'muted');
    secret(comparison, 'Recovery code · ••••••••', 449, 484, 388);
    secret(comparison, 'Recovery code · ••••••••', 873, 484, 391);
    caption(comparison, 'Вложения', 265, 550, 160);
    caption(comparison, 'recovery-codes.txt · 12 КиБ', 449, 550, 388);
    caption(comparison, 'recovery-codes.txt · 20 КиБ', 873, 550, 391);
    button(comparison, 'Просмотреть версию…', 249, 620, 256);
    button(comparison, 'Восстановить версию…', 1008, 700, 280, 'primary');
    confirm('restore-revision', 'Восстановить версию GitHub?', '2026-09-06 18:32:00.000 UTC', 'Восстановить', {detail:'Выбранные данные станут новой текущей версией.\nПрежние сохранённые версии останутся в истории.'});
    confirm('clear-history', 'Очистить историю GitHub?', 'Будут очищены 3 сохранённые версии.', 'Очистить историю', {danger:true, detail:'Текущая запись сохранится. Альтернативные значения\nвыбранных версий перестанут быть доступны.\nКопии на других устройствах могут сохраниться.', h:370});
    // Rebuild the chosen-width inspector instead of resizing a 520 px clone.
    // The transient host has no product artboard or persistence identity.
    const host=figma.createFrame();host.resize(614,713);
    const revision=detail(host,{width:614});
    page('05 · Вкладки записи').appendChild(revision);revision.name='Tabs / saved-revision';revision.x=0;revision.y=0;revision.resize(614,650);
    host.remove();
    boards.push({id:revision.id,name:revision.name,page:'05 · Вкладки записи'});
    revision.findAll(n=>n.name==='Icon button / Редактировать запись').forEach(n=>n.remove());
    revision.children.filter(n=>n.y>=45).forEach(n=>n.y+=32);
    revision.children.find(n=>n.name==='Entry title').resize(526,26);
    const current=button(revision,'Текущая запись',0,45,614,'ghost');
    current.children.find(n=>n.type==='TEXT').textAlignHorizontal='CENTER';

    const attribute = modal('attribute', 'Добавить атрибут', 358);
    field(attribute, 'Ключ', 'Recovery code', 24, 80, 632);
    field(attribute, 'Значение', '••••••••••••', 24, 128, 632, {secret:true});
    check(attribute, 'Защищённое значение', 184, 176, 448, true);
    caption(attribute, 'Скрывается при просмотре и исключается из поиска.', 184, 224, 448);
    footer(attribute, 'Добавить');
    const rename = modal('attachment-rename', 'Переименовать вложение', 250);
    field(rename, 'Имя файла', 'recovery-codes-2026.txt', 24, 90, 632);
    footer(rename, 'Переименовать');
    const pick = modal('icon-picker', 'Выбрать значок', 500);
    const search = inputFrame(pick, 'Icon search', 24, 76, 632); icon(search, 'search', 10, 8); text(search, 'Поиск Lucide', 38, 6, 576, 13, 'muted');
    const iconNames = Object.keys(icons).filter(key=>!['image','link'].includes(key));
    iconNames.forEach((name,i) => {
      const x = 24 + i % 10 * 62, y = 136 + Math.floor(i / 10) * 54;
      box(pick, 'Icon option / ' + name, x, y, 48, 44, name === 'key-round' ? 'selected' : 'panel', 4);
      icon(pick, name, x + 16, y + 14, 'fg');
    });
    caption(pick, 'Выбран: Lucide · key-round', 24, 368, 632);
    footer(pick, 'Выбрать');
    const color = board('03 · Диалоги','Dialog / color-picker',680,520);
    heading(color,'Вид',24,24,632);
    text(color,'Цвет текста',24,84,144,13,'muted');
    colorPickerTrigger(color,'Цвет текста','#E6E6E6',184,78);
    colorPickerPopover(color,184,114);
    const imageUrl=modal('image-url','Загрузить значок по URL',366);
    field(imageUrl,'URL изображения','https://example.test/icon.png',24,82,632);
    caption(imageUrl,'Изображение до 1 МиБ сохранится в БД.\nЗапрос отправляется только по нажатию «Загрузить».',24,144,632,'muted',60);
    footer(imageUrl,'Загрузить');
    const bulk = modal('bulk-icons', 'Загрузить значки группы', 490);
    caption(bulk, 'Работа · 6 записей', 24, 78, 632, 'fg');
    check(bulk, 'Включить вложенные группы', 24, 126, 632);
    check(bulk, 'Заменить уже заданные значки', 24, 174, 632);
    caption(bulk, 'Запросы будут отправлены на сайты из URL записей.', 24, 234, 632);
    notice(bulk, 'partial favicon result', 'Загружено: 4. Пропущено: 1. Ошибка: 1.\nУспешно загруженные значки сохранены.', 24, 298, 632, {action:'Ошибки…', h:76});
    footer(bulk, 'Загрузить', {width:160});
  }
  function buildTrustScenarios() {
    replace('macOS / devices', () => {
      const p = utility('devices', 'Устройства');
      button(p, 'Поделиться…', 1100, 51, 188, 'default', false, 'plus');
      const devices=table(p, 'devices', 249, 122, 1039, [['Устройство',280],['Доступность',200],['Роль',220],['Обмен',339]], [
        ['MacBook Pro','Этот Mac','Управляющее','Подтверждённого обмена ещё нет'],
        ['Устройство · 000000000001','Неизвестно','Доверенное','Подтверждённого обмена ещё нет'],
        ['Устройство · 000000000002','Неизвестно','Доверенное','Подтверждённого обмена ещё нет']
      ],{selected:-1});
      // A remote action is already available in the public projection; unknown
      // presence is not evidence of an online device or a confirmed exchange.
      words(devices).filter(n=>n.characters==='Подтверждённого обмена ещё нет').forEach((n,i)=>{
        if(i){n.y=38+i*48+4;n.resize(168,40);button(devices,'Синхронизировать',879,38+i*48+8,148,'ghost');}
      });
      button(p, 'Действия устройства…', 249, 344, 252);
      heading(p, 'Синхронизация', 249, 422, 960);
      caption(p, 'Доступность удалённых устройств неизвестна.', 249, 466, 960);
      notice(p, 'receive and apply', 'Подтверждённого обмена ещё нет.\nПолучение данных и применение после входа — разные этапы.', 249, 512, 1039, {h:76});
      button(p, 'Синхронизировать', 1064, 628, 224, 'default', false, 'refresh-cw');
      status(p, 'Подтверждённого обмена ещё нет');
      return p;
    });
    replace('Dialog / invite', () => {
      const p = modal('invite', 'Поделиться БД · Рабочая', 650, 744);
      const qr = box(p, 'QR / synthetic invitation', 24, 88, 232, 232, '#FFFFFF');
      const modules = DEMO_INVITATION.modules, unit = 232 / (modules.length + 8);
      const v = figma.createVector(); qr.appendChild(v); v.name = 'QR modules / same data as invitation code';
      const paths = [];
      modules.forEach((row,y) => [...row].forEach((bit,x) => {
        if (bit === '1') { const a=(x+4)*unit,b=(y+4)*unit; paths.push(`M${a} ${b}L${a+unit} ${b}L${a+unit} ${b+unit}L${a} ${b+unit}Z`); }
      }));
      v.vectorPaths = [{windingRule:'NONZERO',data:paths.join('')}]; v.fills=paint('#000000'); v.strokes=[];
      // The path setter normalizes coordinates and can subtract the parent's
      // canvas position. Place the normalized bounds at the intended quiet zone.
      v.x=4*unit; v.y=4*unit;
      text(p, 'Код приглашения', 288, 88, 408, 12, 'muted');
      text(p, DEMO_INVITATION.code.match(/.{1,24}/g).join('\n'), 288, 122, 408, 14, 'fg', 400, 104);
      button(p, 'Копировать код', 288, 244, 216, 'default', false, 'copy');
      caption(p, 'Одноразовое · осталось 04:32', 288, 292, 408);
      rule(p, 24, 352, 696);
      heading(p, 'Устройство 000000000001 запрашивает доступ', 24, 384, 696);
      caption(p, 'Подтвердите подключение своего устройства.\nДля чтения БД на нём потребуется мастер-пароль.', 24, 430, 696, 'muted', 56);
      footer(p, 'Разрешить', {cancel:'Отклонить'}); return p;
    });
    const receive = shell('macOS / receive');
    heading(receive, 'Получить базу данных', 352, 152, 640);
    caption(receive, 'Приглашение', 352, 200, 640);
    multiline(receive, 'Код', DEMO_INVITATION.code, 352, 240, 640, 108);
    button(receive,'Сканировать QR',352,368,216,'default',false,'camera');
    caption(receive, 'Введите код или сканируйте QR. После допуска и загрузки зашифрованной внутренней копии откроется разблокировка с мастер-паролем.', 512, 420, 480, 'muted', 60);
    button(receive, 'Назад', 352, 520, 128);
    button(receive, 'Подключиться', 792, 520, 200, 'primary');
    const scanner = modal('scan-qr', 'Сканировать приглашение', 500, 600);
    const camera = box(scanner, 'Camera preview', 24, 76, 552, 248, 'panel', 4, true);
    box(camera, 'QR capture area', 188, 38, 176, 176, '', 4, true);
    caption(camera, 'Наведите камеру на QR', 96, 216, 360, 'muted', 24);
    caption(scanner, 'Доступ к камере запрашивается средствами macOS.\nQR заполняет код; подключение запускается отдельной кнопкой.', 24, 346, 552, 'muted', 52);
    footer(scanner, 'Ввести код', {kind:'default', width:176});

    function passwordOperation(name, title, action, revoke = false) {
      const p = modal(name, title, 500, 744);
      caption(p, revoke ? 'Устройство 000000000001 будет исключено из доверенных.' : 'Рабочая.taypeer · новое состояние защиты', 24, 78, 696, 'fg');
      field(p, 'Новый пароль', '••••••••••••••••', 24, 140, 696, {secret:true});
      caption(p, 'Качество: высокое', 184, 180, 512, 'success', 24);
      field(p, 'Повтор пароля', '••••••••••••••••', 24, 220, 696, {secret:true});
      caption(p, 'Другим устройствам понадобятся новый пароль\nи настройка Touch ID или биометрии заново\nпосле получения изменений.', 24, 280, 696, 'muted', 72);
      if (revoke) caption(p, 'Ранее полученные данные останутся у устройства 000000000001.', 24, 368, 696, 'warning', 28);
      footer(p, action, {kind:revoke ? 'danger' : 'primary', width:216}); return p;
    }
    replace('Dialog / revoke', () => passwordOperation('revoke','Отозвать доступ 000000000001?','Отозвать доступ',true));
    passwordOperation('change-password','Изменить мастер-пароль','Изменить пароль');
    const protection = modal('protection', 'Параметры защиты БД', 390, 744);
    caption(protection, 'Целевое время\nподготовки ключа', 24, 84, 144, 'muted', 44);
    const kdf = inputFrame(protection, 'KDF target', 184, 84, 536); text(kdf, '1 секунда', 10, 6, 510, 13);
    caption(protection, 'Допустимо 0,5–5 секунд. Калибровка выполняется\nна этом управляющем устройстве; на других устройствах\nфактическое время может отличаться.', 184, 142, 536, 'muted', 72);
    caption(protection, 'Последнее фактическое время: 1,2 с', 184, 236, 536);
    footer(protection, 'Применить', {width:184});
    const handoff = modal('transfer-control', 'Передать управление БД', 430, 744);
    field(handoff, 'Устройство', '000000000001 · доступность неизвестна', 24, 84, 696, {select:true});
    notice(handoff, 'handoff prerequisites', 'Оба устройства должны быть подключены и разблокированы.\nПередачу нужно подтвердить на устройстве 000000000001.', 24, 148, 696, {h:76});
    caption(handoff, 'После передачи этот Mac останется доверенным устройством.\nПароль, допуски и общие параметры перейдут устройству 000000000001.', 24, 252, 696, 'muted', 56);
    footer(handoff, 'Передать управление', {width:240});
    confirm('accept-control', 'Принять управление БД?', 'Рабочая.taypeer · запрос от устройства 000000000002', 'Принять управление', {detail:'Этот Mac станет единственным управляющим устройством.\nПодтверждение завершит начатую передачу.', h:340});
    const recover = modal('recover-control', 'Восстановить управление', 584, 744);
    caption(recover, 'Рабочая.taypeer · исходный файл сохранится', 24, 78, 696, 'fg');
    caption(recover, 'Новая копия будет во внутреннем хранилище.', 24, 130, 696);
    field(recover, 'Новый пароль', '••••••••••••••••', 24, 190, 696, {secret:true});
    field(recover, 'Повтор пароля', '••••••••••••••••', 24, 238, 696, {secret:true});
    notice(recover, 'new trust set', 'Этот Mac станет управляющим нового доверенного набора.\nОстальные устройства потребуется подключить заново.', 24, 310, 696, {h:80});
    caption(recover, 'Прежние допуски не переносятся. Старые копии сохранят\nпрежние данные и пароль.', 24, 412, 696, 'muted', 52);
    footer(recover, 'Восстановить', {width:216});

    const alternatives = utility('alternatives', 'GitHub · история альтернатив');
    table(alternatives, 'history alternatives', 249, 122, 328, [['Поле / история',328]], [['Пароль · 2 варианта'],['Удаление · корзина'],['Группа · 2 варианта']]);
    rule(alternatives, 601, 90, 1, 702);
    heading(alternatives, 'Пароль · выбранное значение', 626, 124, 636);
    caption(alternatives, 'Автор 8d31… · 2026-09-07 09:35:00.000 UTC · выбран автоматически', 626, 180, 636);
    secret(alternatives, '••••••••••••', 654, 224, 610);
    caption(alternatives, 'Автор c29a… · 2026-09-07 09:32:00.000 UTC · альтернатива', 626, 288, 636);
    secret(alternatives, '••••••••••••••••', 654, 332, 610);
    caption(alternatives, 'Оба исходных значения доступны до явной очистки истории.', 626, 420, 638);
    button(alternatives, 'Редактировать запись', 626, 492, 248);
    status(alternatives, 'Объединено · сохранено');
    const pending = utility('pending', 'Отложенные правки · 4');
    table(pending, 'pending edits', 249, 116, 1039, [['Источник',250],['Объект',270],['Причина',519]], [
      ['Автор c29a… · 10:24','GitHub','Устройство 000000000001 отозвано'],
      ['Автор 8d31… · вчера','Старый проект','Объект окончательно очищен'],
      ['Автор 8d31… · 12 сентября','3 записи','Ожидает управляющее устройство'],
      ['Автор c29a… · 10:20','Recovery codes','Ожидается содержимое вложений']
    ]);
    heading(pending, 'GitHub · исходные правки автора c29a…', 249, 388, 1039);
    caption(pending, 'Источник сохранён отдельно. Его просмотр не меняет текущую БД.', 249, 428, 1039);
    text(pending,'Логин',249,484,144,13,'muted');text(pending,'valentin.dev',409,484,640,13);
    rule(pending,249,520,800);
    text(pending, 'Пароль', 249, 534, 144, 13, 'muted'); secret(pending, '••••••••••••', 409, 528, 640);
    field(pending, 'Группа назначения', 'Работа / Сервисы', 249, 584, 800, {select:true});
    button(pending, 'Извлечь запись…', 249, 666, 224, 'primary');
    button(pending, 'Удалить источник…', 489, 666, 240, 'danger');
    caption(pending, 'Остальные допустимые изменения применяются независимо.', 249, 726, 1000);
    status(pending, 'Получено · 4 отложенных источника', 'warning');
    confirm('extract-pending', 'Извлечь выбранную запись?', 'GitHub → Работа / Сервисы', 'Извлечь запись', {detail:'Будет создана новая запись от этого устройства\nс сохранением происхождения автора c29a…\nДопуск устройства 000000000001 не восстанавливается.', h:370});
    confirm('delete-pending', 'Удалить отложенный источник?', 'Автор c29a… · GitHub · сегодня, 10:24', 'Удалить источник', {danger:true, detail:'Непринятые данные этого источника станут недоступны.\nУже принятые изменения и другие источники сохранятся.', h:340});
  }
  function buildTransferScenarios() {
    const gen = art('Dialog / generator');
    words(gen).forEach(n => {
      if(n.characters === '24') n.characters = '30';
      if(n.characters === '24 символа') n.characters = '30 символов';
      if(n.characters === 'Энтропия: 157,3 бит') n.characters = 'Энтропия: 196,64 бит';
      if(n.characters.startsWith('mT7!')) n.characters = 'mT7!qR4#vN9@kL2$wH6%pD8&xC3?zB';
    });
    const phrase = board('03 · Диалоги', 'Dialog / passphrase', 744, 438);
    const result = inputFrame(phrase, 'Generated passphrase', 24, 24, 608, 40);
    const phraseText = 'river-candle-paper-meadow-copper-sunset';
    text(result, phraseText, 12, 10, 540, 14); ib(result,'eye',572,4);
    ib(phrase,'dice-5',640,28).name='Icon button / Сгенерировать фразу'; ib(phrase,'copy',688,28);
    box(phrase,'Phrase quality',24,76,696,3,'success');
    text(phrase,'Качество: высокое',24,92,220,12,'muted');
    text(phrase,phraseText.length+' символов',258,92,220,12,'muted').textAlignHorizontal='CENTER';
    text(phrase,'Энтропия: 77,55 бит',500,92,220,12,'muted').textAlignHorizontal='RIGHT';
    text(phrase,'Пароль',32,144,104,13,'muted'); text(phrase,'Парольная фраза',152,144,264,13,'fg',500);
    rule(phrase,24,176,696); box(phrase,'Selected tab / Парольная фраза',144,175,180,2,'muted');
    field(phrase,'Количество слов','6',24,202,696);
    field(phrase,'Разделитель','-',24,250,696);
    caption(phrase,'EFF Long Wordlist · английский · работает без сети',184,300,536);
    footer(phrase,'Использовать',{cancel:'Закрыть',width:184});
    const exclusions = modal('generator-exclusions','Параметры генератора',392);
    check(exclusions,'Исключить похожие символы',24,80,632,true);
    field(exclusions,'Исключить символы','O0Il1',24,140,632);
    caption(exclusions,'Длина пароля: 1–256 символов. Выбранные наборы\nобразуют общий алфавит после исключений.',24,204,632,'muted',56);
    footer(exclusions,'Готово');

    const drafts = utility('drafts', 'Локальные черновики');
    table(drafts, 'local drafts', 249, 122, 1039, [['Объект',380],['Ввод',380],['Состояние',279]], [
      ['GitHub','Незавершённая дата','Сохранён на этом Mac'],
      ['Новая запись','Название и заметки','Сохранён на этом Mac'],
      ['Инфраструктура','Описание группы','Сохранён на этом Mac']
    ]);
    caption(drafts, 'Черновики зашифрованы и не передаются другим устройствам.', 249, 350, 1039);
    button(drafts, 'Открыть редактор', 249, 420, 208);
    button(drafts, 'Удалить черновик', 473, 420, 224, 'danger');
    caption(drafts, 'При открытии объекта его ввод продолжается автоматически.', 249, 492, 1039);
    status(drafts, '3 локальных черновика');
  }

  function buildComponentSheets() {
    const nav = sheet('Menus / navigation','Навигация и команды БД','Фрагменты раскрытых меню. Переходы и условия доступны в карте сценариев.',1100);
    menu(nav,'Селектор открытых БД',24,112,392,[['Рабочая.taypeer','', 'selected'],'Личная.taypeer · заблокирована','Открыть БД…','Создать БД…','Получить БД…','Заблокировать БД','Закрыть БД']);
    menu(nav,'Меню текущей БД',448,112,392,['Поделиться…','Устройства','Черновики','Отложенные правки · 4','Корзина','Перенести рабочий файл…','Восстановить управление…']);
    menu(nav,'Область поиска',872,112,424,[['Эта база','', 'selected'],'Все разблокированные базы']);
    menu(nav,'Видимость колонок',872,300,424,['✓ Название','✓ Логин','URL','Заметки','Изменение','✓ База / группа','Сбросить раскладку']);
    const searchResult = sample(nav,'Переход из общего поиска',24,480,392,158);
    caption(searchResult,'GitLab · Личная / Сервисы',16,18,360,'fg');
    button(searchResult,'К результатам поиска',16,76,280,'default',false,'arrow-left');
    const groupEmpty = sample(nav,'Пустая выбранная группа',24,714,392,134);
    caption(groupEmpty,'В этой группе пока нет записей.',16,18,360);
    button(groupEmpty,'Создать запись…',16,70,224,'default',false,'file-plus-2');
    const noResults = sample(nav,'Нет результатов',448,640,392,142);
    caption(noResults,'По запросу «invoice» ничего не найдено.',16,18,360);
    button(noResults,'Очистить поиск',16,76,216);
    menu(nav,'Последняя БД / файл недоступен',872,632,424,['Выбрать файл снова…','Отмена']);
    menu(nav,'Фильтр записей',448,860,392,[['Все записи','','selected'],'Локальные черновики']);

    const actions = sheet('Menus / objects','Действия над объектами','Все команды доступны без наведения; деструктивные операции требуют точного подтверждения.',1120);
    menu(actions,'Группа',24,112,392,['Создать группу…','Изменить группу…','Клонировать группу…','Переместить группу…','История группы…',['Удалить группу…','','danger'],'Загрузить значки…']);
    menu(actions,'Запись',448,112,392,['Редактировать запись','Клонировать запись…','Переместить в группу…',['Удалить запись…','','danger'],'Копировать логин','Копировать пароль']);
    menu(actions,'Вложение / режим правок',872,112,424,['Сохранить наружу…','Переименовать…','Заменить файлом…',['Удалить вложение','','danger']]);
    menu(actions,'Пустое место дерева',24,424,392,['Создать группу…']);
    menu(actions,'Атрибут / режим правок',448,424,392,['Показать значение','Копировать значение',['Удалить атрибут','','danger']]);
    menu(actions,'История',872,350,424,['Просмотреть версию…','Сравнить с текущей…','Восстановить версию…',['Очистить историю…','','danger']]);
    menu(actions,'Доверенное устройство',24,570,392,['Синхронизировать','Передать управление…',['Отозвать доступ…','','danger']]);
    const drag = sample(actions,'Перемещение группы',448,650,392,216);
    ['Работа','    Сервисы','    Инфраструктура','Личное'].forEach((s,i)=>{
      text(drag,s,28,20+i*40,330,13); icon(drag,'folder',8,22+i*40);
    });
    box(drag,'Drop indicator / sibling order',24,92,344,2,'fg');
    const nesting=sample(actions,'Перемещение внутрь группы',872,650,424,180);
    box(nesting,'Drop target',12,14,400,40,'selected',4,true); icon(nesting,'folder',24,26); text(nesting,'Работа',52,24,352,13);
    caption(nesting,'Сервисы → Работа',24,86,376);
    caption(actions,'Создание и изменение группы используют Dialog / group; URL значка открывает Dialog / image-url.\nРодитель входит в общий черновик. Клонирование начинает с родителя исходной группы и новых ID всего поддерева.\nКлонирование записи открывает новый черновик в её группе.',24,984,1272,'muted',72);

    const session = sheet('States / session','Вход, черновики и надёжное сохранение','Варианты общих компонентов: причина, доступное действие и сохранённый ввод.',1980);
    const login = sample(session,'Неверный пароль / Touch ID недоступен',24,112,616,218);
    field(login,'Мастер-пароль','••••••••••••',16,24,584,{secret:true,error:true});
    caption(login,'Не удалось разблокировать БД. Проверьте пароль.',176,70,408,'danger',40);
    caption(login,'Touch ID недоступен. Введите мастер-пароль.',16,124,584);
    button(login,'Разблокировать',360,170,240,'primary');
    const rotation = sample(session,'Вход после изменения защиты',672,112,624,218);
    notice(rotation,'new password','Защита БД изменилась. Введите новый мастер-пароль.\nБиометрию потребуется включить заново.',16,20,592,{h:76});
    field(rotation,'Новый пароль','',16,116,592,{secret:true});
    button(rotation,'Разблокировать',368,168,240,'primary');
    const draft = sample(session,'После разблокировки / сохранённый черновик',24,394,616,206);
    heading(draft,'Локальные черновики · 3',16,20,584);
    caption(draft,'Ввод автоматически продолжается при открытии объекта.',16,66,584);
    button(draft,'Удалить черновик',16,144,208,'danger');
    button(draft,'Открыть объект',392,144,208);
    const draftError = sample(session,'Ошибка записи черновика / БД уже заблокирована',672,394,624,206);
    notice(draftError,'draft lost','Не удалось сохранить черновик: недостаточно места.\nБД заблокирована. Восстановление этих правок недоступно.',16,20,592,{tone:'danger',h:88});
    button(draftError,'Понятно',432,144,176);
    const saving = sample(session,'Создание / подготовка ключа',24,676,616,202);
    progress(saving,'Подготовка ключа и создание БД…',16,24,584,0.35);
    button(saving,'Отмена',264,138,144,'disabled');
    button(saving,'Создание…',424,138,176,'disabled');
    const saveError = sample(session,'Ошибка подтверждения записи',672,676,624,202);
    notice(saveError,'write failure','Не удалось сохранить: нет доступа к файлу.\nИзменения остались в форме.',16,20,592,{tone:'danger',h:80});
    button(saveError,'Вернуться',208,138,176); button(saveError,'Повторить',400,138,208,'primary');
    notice(session,'missing file','Внутренняя рабочая копия «Рабочая.taypeer» не найдена.',24,966,616,{action:'Выбрать снова…'});
    notice(session,'corrupt file','Файл повреждён. Исходный файл не изменён.',672,966,624,{tone:'danger',action:'Выбрать файл…'});
    notice(session,'biometric setup','Touch ID настраивается только для этой БД на этом Mac.',24,1070,616,{action:'Включить…',h:84});
    notice(session,'lost password','Без мастер-пароля и работающей биометрии\nвосстановить доступ невозможно.',672,1070,624,{h:84});
    const moved=sample(session,'Перенос рабочего файла / завершён',24,1210,616,202);
    heading(moved,'Рабочий файл перенесён',16,20,584);
    caption(moved,'~/Documents/Taypeer/Рабочая.taypeer',16,64,584,'fg',24);
    caption(moved,'Запись и сохранность подтверждены. Каталог БД обновлён;\nтекущая рабочая копия находится по новому адресу.',16,108,584,'muted',64);
    const moveFailure=sample(session,'Перенос рабочего файла / ошибка или отмена',672,1210,624,202);
    notice(moveFailure,'move database failure','Не удалось перенести файл: нет доступа к месту.\nПрежняя рабочая копия остаётся текущей.',16,20,592,{tone:'danger',h:80});
    caption(moveFailure,'Отмена выбора места не меняет файл или каталог.\nОшибку можно исправить и повторить перенос.',16,124,592,'muted',56);
    const knownFile=sample(session,'Повторное открытие известной БД',24,1500,616,226);
    heading(knownFile,'Открыта существующая рабочая копия',16,20,584);
    caption(knownFile,'Выбранный .taypeer уже зарегистрирован.\nСуществующая рабочая копия открывается автоматически.',16,64,584,'muted',56);
    caption(knownFile,'Дубликат не создан. Исходный файл не перезаписан;\nнового сетевого допуска нет.',16,148,584,'muted',56);
    const linux=sample(session,'Linux / общий desktop',672,1500,624,392);
    field(linux,'Мастер-пароль','••••••••••••',16,20,592,{secret:true});
    button(linux,'Разблокировать',384,76,224,'primary');
    settingGroup(linux,'Настройки устройства',132,[{label:'Автоблокировка',value:'5 минут'},{label:'Очистка буфера',value:'30 секунд'}]);
    caption(linux,'Touch ID скрыт. Используются системные файловые диалоги.\nCtrl+F — поиск; Ctrl+S — сохранить.\nКомпозиция записей и правила черновиков общие с macOS.',16,300,592,'muted',72);

    const exchange = sheet('States / exchange','Получение БД и обмен','Получение подтверждает сохранение зашифрованных данных. Применение доступно после входа.',1580);
    const waiting=sample(exchange,'Получение БД / ожидание подтверждения',24,112,616,170);
    heading(waiting,'Ожидается подтверждение',16,20,584);
    caption(waiting,'Разрешите подключение этого Mac\nна управляющем устройстве.',16,58,584,'muted',48);
    button(waiting,'Отменить',424,122,176);
    const downloading=sample(exchange,'Получение БД / место и загрузка',672,112,624,220);
    text(downloading,'Хранение',16,26,144,13,'muted');
    text(downloading,'Внутренняя рабочая копия',176,26,416,13);
    progress(downloading,'Получено 1,8 из 2,4 МиБ',16,80,592,0.75);
    button(downloading,'Отменить',416,170,192);
    const expiration=sample(exchange,'Приглашение истекло / управляющий',24,372,616,162);
    caption(expiration,'Приглашение истекло. Код и QR больше не действуют.',16,22,584,'warning',48);
    button(expiration,'Создать новое',360,108,240,'primary');
    const disconnected=sample(exchange,'Получение прервано',672,412,624,162);
    caption(disconnected,'Соединение прервано. Сохранённая часть загрузки\nостанется доступна для продолжения.',16,22,592,'muted',52);
    button(disconnected,'Продолжить',368,108,240,'primary');
    notice(exchange,'rejected invitation','Управляющее устройство отклонило подключение.',24,604,616,{action:'Ввести другой код',h:76});
    notice(exchange,'used invitation','Приглашение уже использовано.',672,644,624,{action:'Ввести другой код',h:76});
    notice(exchange,'sync wait','Ожидание устройства 000000000002.\nЛокальная работа доступна.',24,730,616,{action:'Повторить'});
    notice(exchange,'sync connecting','Соединение с устройством 000000000001 через relay…',672,770,624,{h:68});
    notice(exchange,'stored not applied','Изменения получены. Для применения войдите в БД.',24,838,616,{action:'Разблокировать',h:76});
    notice(exchange,'applied','Изменения применены · сегодня, 10:32',672,878,624,{tone:'success'});
    notice(exchange,'receive disk failure','Недостаточно места. Получение не завершено.',24,958,616,{tone:'danger',action:'Повторить',h:76});
    notice(exchange,'direct unavailable','Прямое соединение недоступно. Relay отключены.',672,998,624,{action:'Настройки…',h:76});
    notice(exchange,'camera denied','Камера недоступна. Можно ввести код приглашения.',24,1078,616,{action:'Ввести код',h:76});
    notice(exchange,'handoff waiting','Передача управления начата.\nОжидается устройство 000000000001.',672,1118,624,{action:'Продолжить',h:76});
    const firstUnlock=sample(exchange,'После перезапуска / до первого входа',24,1290,616,214);
    heading(firstUnlock,'Обмен этой БД ещё не запущен',16,20,584);
    caption(firstUnlock,'После перезапуска сначала разблокируйте эту БД.\nВход в другую БД не активирует её обмен.',16,66,584,'muted',56);
    button(firstUnlock,'Разблокировать',376,158,224);
    const relocked=sample(exchange,'После первого входа / повторная блокировка',672,1290,624,214);
    heading(relocked,'Зашифрованный обмен продолжается',16,20,592);
    caption(relocked,'Открытые данные и ключи чтения недоступны.\nНовые изменения надёжно принимаются без применения;\nдля применения нужно снова разблокировать эту БД.',16,68,592,'muted',80);

    const cases=sheet('States / alternatives','История альтернатив и отложенные данные','Объединение автоматическое; исходные значения доступны в истории.',1260);
    notice(cases,'workspace conflicts','Объединено. Альтернативные значения доступны в истории.',24,112,1272,{action:'История…'});
    const deleted=sample(cases,'Удаление и параллельная правка',24,234,616,246);
    heading(deleted,'Wi-Fi · объект находится в корзине',16,20,584);
    caption(deleted,'Автор c29a… удалил запись. Автор 8d31… изменил пароль.',16,66,584);
    secret(deleted,'••••••••••••',16,110,584);
    caption(deleted,'Удаление выбрано автоматически.',16,188,280);
    button(deleted,'Восстановить…',336,188,264,'primary');
    const location=sample(cases,'Конкурирующее размещение',672,234,624,246);
    heading(location,'Сервисы · выбранное размещение',16,20,592);
    caption(location,'Работа / Инфраструктура · автор 8d31… · выбран',16,64,592);
    caption(location,'Личное · автор c29a… · альтернатива',16,110,592);
    caption(location,'Цикл автоматически разрывается в корне.',16,156,592);
    button(location,'История группы…',344,204,264);
    const duplicateAttr=sample(cases,'Совпадающие ключи / защита атрибута',24,550,616,256);
    heading(duplicateAttr,'Два атрибута «Recovery code»',16,18,584);
    caption(duplicateAttr,'ID a1 · защищён',16,48,584,'muted',20);
    secret(duplicateAttr,'••••••••••••',16,76,584);
    caption(duplicateAttr,'ID b2 · защищён',16,120,584,'muted',20);
    secret(duplicateAttr,'••••••••••••',16,148,584);
    caption(duplicateAttr,'Одинаковые имена допустимы. Оба атрибута сохранены.',16,206,584,'muted',32);
    const revoked=sample(cases,'Зависимость от отозванного автора',672,550,624,256);
    caption(revoked,'Для переноса нужны ещё не принятые данные\nотозванного устройства 000000000001.\nОстальные допустимые правки уже применены.',16,22,592,'muted',58);
    button(revoked,'Просмотреть источник…',16,112,312);
    caption(revoked,'Источник остаётся до успешного переноса\nили отдельного удаления.',16,170,592,'muted',56);
    notice(cases,'late purged','Пришли правки окончательно очищенного объекта.\nОни сохранены отдельно и не возвращают объект автоматически.',24,888,616,{action:'Просмотреть…',h:100});
    notice(cases,'schema waiting','Правки сохранены и ожидают управляющее устройство.',672,888,624,{action:'Устройства',h:100});
    notice(cases,'control divergence','Обнаружено расхождение управления. Обмен остановлен.\nЛокальное чтение доступно.',24,1052,1272,{tone:'danger',action:'Восстановить…',h:84});

    const prefs=sheet('States / preferences','Настройки и ограничения роли','Параметры устройства применяются сразу; защищённые операции БД требуют отдельного подтверждения.',2390);
    menu(prefs,'Тема',24,112,392,[['Системная','','selected'],'Светлая','Тёмная']);
    menu(prefs,'Relay',448,112,392,[['Общие relay','','selected'],'Собственные relay','Отключены']);
    menu(prefs,'Очистка буфера',872,112,424,[['Через 30 секунд','','selected'],'Другой интервал…','Не очищать']);
    const timers=sample(prefs,'Произвольный интервал',24,330,616,196);
    field(timers,'Очистка буфера','45 секунд',16,24,584);
    field(timers,'Автоблокировка','10 минут',16,78,584);
    caption(timers,'Блокировка ОС или сон блокируют БД немедленно.',16,142,584);
    const relay=sample(prefs,'Собственные relay',672,330,624,196);
    field(relay,'Relay URL','https://relay.example.test',16,24,592);
    button(relay,'Добавить адрес',176,80,208);
    caption(relay,'Настройка относится к этому устройству.',16,142,592);
    const invalid=sample(prefs,'Ошибка настройки / значение не применено',24,602,616,182);
    field(invalid,'Очистка буфера','0',16,24,584,{error:true});
    caption(invalid,'Введите положительное число секунд\nили выберите «Не очищать».',176,76,408,'danger',52);
    const member=sample(prefs,'Обычное доверенное устройство',672,602,624,182);
    caption(member,'Управляющее устройство: 000000000002',16,20,592,'fg');
    button(member,'Поделиться…',16,70,208,'disabled');
    button(member,'Отозвать доступ…',240,70,240,'disabled');
    caption(member,'Приглашения, пароль, защита и общие лимиты\nменяются на управляющем устройстве.',16,120,592,'muted',48);
    const limits=sample(prefs,'Подтверждение общих лимитов',24,864,616,254);
    field(limits,'Одно вложение','20 МиБ',16,22,584);
    field(limits,'Все вложения','200 МиБ',16,70,584);
    caption(limits,'Изменения распространятся на доверенные устройства.\nМаксимум: 100 МиБ на файл и 1 ГиБ на БД.',16,122,584,'muted',54);
    button(limits,'Отмена',248,204,144); button(limits,'Применить',408,204,192,'primary');
    const format=sample(prefs,'Миграция / управляющий недоступен',672,864,624,254);
    notice(format,'migration waiting','Обновление формата ожидает управляющее устройство\n000000000002 и выполнится автоматически после его входа.',16,20,592,{tone:'muted',h:84});
    button(format,'Устройства',352,126,256);
    caption(format,'Поддерживаемое локальное чтение доступно.',16,196,592);
    const filtered=sample(prefs,'Settings · поиск по заголовку параметра',24,1208,616,300);
    const query=box(filtered,'Settings search / query',16,16,584,32,'bg',4,true);
    icon(query,'search',10,8);text(query,'Тема',34,6,510,14);ib(query,'x',552,0);
    heading(filtered,'Устройство',16,72,584);
    settingGroup(filtered,'Внешний вид',104,[{label:'Тема',value:'Системная'}]);
    const noSettings=sample(prefs,'Settings · нет результатов',672,1208,624,300);
    const noQuery=box(noSettings,'Settings search / no matches',16,16,592,32,'bg',4,true);
    icon(noQuery,'search',10,8);text(noQuery,'Несуществующий параметр',34,6,518,14);ib(noQuery,'x',560,0);
    caption(prefs,'Поиск оставляет только подходящие параметры.\nОн не меняет значения и не подтверждает форму БД.',24,1560,616,'muted',56);
    caption(prefs,'При отсутствии результатов Kit оставляет область пустой.\nОчистка запроса возвращает список параметров.',672,1560,624,'muted',56);
    const accessSettings=sample(prefs,'База данных / Устройства и доступ',24,1690,616,248);
    settingGroup(accessSettings,'Устройства и доступ',16,settingsAccessItems());
    const fileSettings=sample(prefs,'База данных / Рабочий файл',672,1690,624,296);
    settingGroup(fileSettings,'Рабочий файл',16,settingsFileItems());
    const dataSettings=sample(prefs,'База данных / Переходы к данным',24,2040,1272,288);
    settingGroup(dataSettings,'Данные',16,settingsDataItems());

    const entry=sheet('States / entry','Поля записи, вложения и оформление','Варианты в пределах общего черновика; исторические секреты раскрываются только по действию.',1540);
    const expiry=sample(entry,'Срок действия / включён',24,112,616,250);
    check(expiry,'Срок действия',16,16,584,true);
    field(expiry,'Дата','15.12.2026',16,66,584,{select:true});
    button(expiry,'Через месяц',176,124,176); button(expiry,'Через год',368,124,168);
    caption(expiry,'Выбрано: 15 декабря 2026',176,188,424);
    const attributeError=sample(entry,'Ошибка ключа атрибута',672,112,624,250);
    field(attributeError,'Ключ','',16,24,592,{error:true});
    caption(attributeError,'Введите имя атрибута.',176,76,416,'danger',44);
    field(attributeError,'Значение','••••••••••••',16,136,592,{secret:true});
    check(attributeError,'Защищённое значение',176,190,416,true);
    const blob=sample(entry,'Добавление сверх лимита',24,446,616,210);
    caption(blob,'archive.zip · 12 МиБ',16,22,584,'fg');
    notice(blob,'attachment too large','Размер превышает лимит 10 МиБ на вложение.',16,70,584,{tone:'danger',h:66});
    button(blob,'Выбрать другой…',304,156,296);
    const quota=sample(entry,'Превышение после объединения',672,446,624,210);
    caption(quota,'Вложения: 112 / 100 МиБ',16,22,592,'warning');
    caption(quota,'Принятые файлы сохранены. Новые добавления недоступны\nдо очистки или повышения общего лимита.',16,66,592,'muted',54);
    button(quota,'Добавить…',16,156,176,'disabled'); button(quota,'Настройки БД',368,156,240);
    const replaceFile=sample(entry,'Замена вложения',24,744,616,224);
    fileField(replaceFile,'Новый файл','recovery-codes-2026.txt',16,24,584);
    caption(replaceFile,'Содержимое будет заменено после сохранения записи.\nПредыдущая версия останется в истории.',16,86,584,'muted',56);
    button(replaceFile,'Заменить',392,170,208,'primary');
    const imageError=sample(entry,'Изображение / ошибка загрузки',672,744,624,224);
    field(imageError,'URL иконки','https://example.test/icon.png',16,24,592);
    notice(imageError,'image size','Изображение превышает 1 МиБ. Выберите другой файл.',16,82,592,{tone:'danger',h:72});
    button(imageError,'Из файла…',16,176,224); button(imageError,'Загрузить',368,176,240);
    notice(entry,'retained blobs','Вложение удалено из записи, но используется историей.\nЕго содержимое пока занимает место.',24,1058,616,{action:'История',h:88});
    notice(entry,'missing blob','Ожидается содержимое вложения. Сохранение наружу\nбудет доступно после его получения.',672,1058,624,{action:'Повторить обмен',h:88});
    const emptyAlphabet=sample(entry,'Генератор / пустой алфавит',24,1206,616,208);
    notice(emptyAlphabet,'empty alphabet','После исключений не осталось символов.\nИзмените наборы или исключения.',16,20,584,{tone:'danger',h:80});
    button(emptyAlphabet,'Сгенерировать',16,138,256,'disabled'); button(emptyAlphabet,'Использовать',320,138,280,'disabled');
    const copied=sample(entry,'Копирование / исходная запись сохранена',672,1206,624,208);
    notice(copied,'copied','Пароль скопирован. Очистка через 30 секунд.',16,20,592,{tone:'success',h:76});
    caption(copied,'Таймер удаляет только значение, скопированное Taypeer.\nПоследующее копирование другим приложением сохраняется.',16,124,592,'muted',64);

    const compatibility=sheet('States / compatibility','Совместимость, перенос и восстановление','Ограниченный доступ имеет явную причину. Исходные файлы сохраняются при ошибках.',1670);
    const readOnly=sample(compatibility,'Чтение без поддержки записи',24,112,616,212);
    notice(readOnly,'read only','Доступно только чтение.\nДля изменений обновите Taypeer.',16,20,584,{h:76});
    button(readOnly,'Редактировать',16,144,208,'disabled'); button(readOnly,'Копировать логин',352,144,248);
    const noAdmission=sample(compatibility,'Файл на новом устройстве / нет допуска',672,112,624,212);
    caption(noAdmission,'БД открыта для чтения. Этот Mac ещё не подключён\nк доверенному набору устройств.',16,22,592,'muted',56);
    button(noAdmission,'Подключить…',16,112,240); button(noAdmission,'Восстановить управление…',272,112,336);
    notice(compatibility,'unsupported read','Для открытия этой БД обновите Taypeer.\nИсходный файл не изменён.',24,410,616,{action:'Назад',h:88});
    notice(compatibility,'unsupported sync','Для обмена с устройством 000000000002\nнужна совместимая версия Taypeer.',672,410,624,{action:'Устройства',h:88});
    caption(compatibility,'Несколько локальных черновиков сохраняются независимо.',24,566,616);
    caption(compatibility,'Внешний .taypeer копируется во внутреннее хранилище.',672,566,624);
    const history=sample(compatibility,'История группы и базы данных',24,734,616,700);
    heading(history,'Группа · сохранённая и текущая версии',16,18,584);
    const groupComparison=table(history,'group revision comparison',16,60,584,[['Поле',144],['Сохранённая',220],['Текущая',220]],[
      ['Название','Инфраструктура','Инфраструктура'],
      ['Описание','Серверы','Серверы и сервисы'],
      ['Значок','Lucide · folder','Lucide · key-round'],
      ['Родитель','Работа','Личное']
    ],{selected:-1});
    groupComparison.children.filter(n=>n.type==='TEXT'&&n.characters.startsWith('Lucide · ')).forEach(n=>{
      icon(groupComparison,n.characters.endsWith('folder')?'folder':'key-round',n.x,n.y+2);
      n.x+=24;n.resize(n.width-24,n.height);
    });
    field(history,'Родитель','Работа',16,310,584,{select:true});
    caption(history,'При восстановлении выберите активную группу\nили верхний уровень. ID группы сохраняется.',176,354,424,'muted',52);
    button(history,'Восстановить группу',16,416,224);
    heading(history,'БД · только название и описание',16,474,584);
    table(history,'database revision comparison',16,516,584,[['Поле',144],['Сохранённая',220],['Текущая',220]],[
      ['Название','Рабочая','Рабочая'],['Описание','Рабочие сервисы','Сервисы и проекты']
    ],{selected:-1});
    button(history,'Восстановить метаданные БД',16,662,280);
    const operation=sample(compatibility,'Надёжное сохранение / миграция',672,734,624,700);
    progress(operation,'Сохранение результата…',16,22,592,0.65);
    button(operation,'Сохранение…',352,146,256,'disabled');
    rule(operation,16,212,592);
    heading(operation,'Перед восстановлением или очисткой истории',16,244,592);
    caption(operation,'Текущая форма автоматически сохраняется в БД\nили как зашифрованный локальный черновик.\nДиалог «Сохранить / Не сохранять / Остаться» не открывается.',16,288,592,'muted',84);
    notice(operation,'history draft preflight failure','Оба способа сохранения завершились ошибкой.\nФорма остаётся открытой; действие с историей не начато.',16,414,592,{tone:'danger',h:100});
    caption(operation,'Сравнение не прерывает черновик. Окончательная очистка\nпо-прежнему требует отдельного подтверждения.',16,558,592,'muted',64);
    notice(compatibility,'migration failure','Не удалось записать обновлённую БД.\nИсходная исправная копия сохранена.',24,1530,616,{tone:'danger',action:'Повторить',h:100});
    caption(compatibility,'Рабочая копия надёжно сохранена во внутреннем хранилище.',672,1530,624);
    const empty=art('macOS / empty').children.find(n=>n.name==='Table / entries');
    caption(empty,'Добавьте группу, затем создайте запись.',16,148,empty.width-32);
    const fresh=art('macOS / new-entry').findAll(n=>n.name==='Entry row / GitHub')[0];
    if(fresh)fill(fresh,'bg');
  }
  function buildReviewVariants() {
    const light = LIGHT_PALETTE;
    const lightCollection = figma.createVariableCollection('Taypeer · semantic / light');
    const lightVars = Object.fromEntries(Object.entries(light).map(([key,value])=>[key,figma.createVariable(key,'COLOR',lightCollection.id,{...rgb(value),a:1})]));
    function role(color) {
      return Object.entries(P).find(([,value]) => {const c=rgb(value);return ['r','g','b'].every(k=>Math.abs(color[k]-c[k])<0.001);})?.[0];
    }
    function recolor(n) {
      for(const prop of ['fills','strokes']) {
        const paints = n[prop];
        if(!Array.isArray(paints)||!paints.length)continue;
        const roles=paints.map(p=>p.type==='SOLID'?role(p.color):null);
        n[prop]=paints.map((p,i)=>roles[i]?{...p,color:rgb(light[roles[i]])}:p);
        roles.forEach((r,i)=>{if(r)figma.bindVariable(n.id,`${prop}/${i}/color`,lightVars[r].id);});
      }
      if(n.children)n.children.forEach(recolor);
    }
    for(const [source,name] of [['macOS / main','main'],['macOS / edit','edit'],['macOS / settings','settings'],['macOS / unlock','unlock'],['Dialog / create','create']]) {
      recolor(duplicate(source,'QA / light-'+name,qaPage));
    }
    function sizePreview(name,w,h,font) {
      const p=shell('QA / '+name,{w,h,destination:qaPage});
      sidebar(p);
      collectionPane(p,false,true,false,{font});
      const inspector=detail(p,{edit:true});
      // Increased-text control variants reflow the actual shared card grid.
      const factor=font/16;
      for(const node of inspector.findAll(n=>n.type==='TEXT')) {
        node.fontSize=node.fontSize*factor;
        node.resize(node.width,Math.max(node.height,Math.ceil(node.fontSize*1.4)));
      }
      return p;
    }
    sizePreview('minimum-1100-720',1100,720,16);
    sizePreview('font-16',1320,820,16);
    sizePreview('font-18',1320,820,18);
  }
  function buildFlowMap() {
    const p=board(flowPage,'Flow / macOS-v1',1320,1780);
    text(p,'macOS · карта сценариев v1',24,24,1272,24,'fg',500,36);
    caption(p,'Точки входа, решения и результаты. Карта относится к макетам; готовность кода определяется roadmap.',24,78,1272);
    const flows=[
      ['01 · Начало работы','Приветствие → создать / открыть\n→ разблокировать → пустая БД\n→ первая группа → новая запись','welcome · create · unlock\nempty · group · new-entry'],
      ['02 · Повседневная работа','Группа → запись → вкладки\n→ правки → Сохранить\n→ новая сохранённая версия','main · edit · Вкладки записи\nMenus / objects'],
      ['03 · Навигация и поиск','Селектор БД → область поиска\n→ результат в другой БД\n→ к исходным результатам','search · Menus / navigation\nsettings-locked'],
      ['04 · История и корзина','История записи / группы / БД\n→ сравнение → восстановить\nКорзина → активное назначение','history-compare · trash\nStates / compatibility · restore-destination'],
      ['05 · Вложения и оформление','Правки → атрибут / вложение\n→ иконка / цвет → Сохранить\nЛимит → очистка / настройки','attribute · icon-picker · color-picker\nStates / entry'],
      ['06 · Генерация','Поле пароля → генератор\n→ пароль / фраза → настройки\n→ использовать в черновике','generator · passphrase\ngenerator-exclusions'],
      ['07 · Получение БД','Поделиться → код / QR\n→ получатель → разрешить\n→ внутренняя копия → вход','invite · receive · scan-qr\nStates / exchange · unlock'],
      ['08 · Управление доступом','Устройства → передать / отозвать\nНовый пароль → новая защита\nПотеря управляющего → новый набор','transfer-control · accept-control\nrevoke · recover-control'],
      ['09 · Получение и применение','Ожидание → соединение → получение\n→ надёжное сохранение → вход\n→ применение / отложенные правки','devices · States / exchange\npending · alternatives'],
      ['10 · Автоматическое объединение','Конкурентные правки → выбранное значение\nИстория → исходные альтернативы\nНедостоверный источник → изоляция','alternatives · pending\nStates / alternatives'],
      ['11 · Черновики и хранение','Ввод → локальный черновик → продолжить\nВнешний файл → рабочая копия\nМеню БД → перенос → новое место','drafts · create · receive\nmove-database · States / session'],
      ['12 · Совместимость и защита','Открытие → чтение / обновить\nУправляющий → автоматическая миграция\nРасхождение → восстановить управление','States / compatibility\nsettings-database · recover-control']
    ];
    flows.forEach(([title,steps,refs],i)=>{
      const x=24+i%3*432,y=144+Math.floor(i/3)*326;
      const n=box(p,'Flow / '+title,x,y,408,290,'panel',4,true);
      heading(n,title,16,18,376);
      caption(n,steps,16,66,376,'fg',112);
      rule(n,16,192,376);
      caption(n,refs,16,214,376,'muted',56);
    });
    heading(p,'Общие правила перехода',24,1482,1272);
    caption(p,'Ввод → кнопка Сохранить → надёжная запись. При уходе: Сохранить / Не сохранять / Остаться.\nНесколько зашифрованных черновиков; ввод продолжается при открытии объекта. Блокировка выполняется сразу.\nПеред восстановлением / очисткой истории форма сохраняется в БД или локальный черновик без диалога выбора.\nОшибка обоих путей оставляет форму открытой. Создание и получение используют внутреннее хранилище.',24,1532,1272,'muted',112);
    caption(p,'Полная матрица требований и состояний: wireframes/COVERAGE.md',24,1676,1272,'muted',36);
    replace('Taypeer / обзор',()=>{
      const n=board('00 · Начать здесь','Taypeer / обзор',1320,950);
      text(n,'Taypeer',32,32,1256,32,'fg',500,46);
      heading(n,'macOS · полный набор сценариев первого релиза',32,100,1256);
      const rows=[['01 · macOS','Рабочие экраны и новые задачи: корзина, история, получение БД, отложенные правки'],['02 · Android','Исходные мобильные макеты'],['03 · Диалоги','Формы и подтверждения: данные, устройства, перенос, восстановление'],['04–05 · Компоненты и вкладки','Базовые компоненты, семантические цвета, общая область правок'],['06 · Состояния и меню','Ошибки, ожидание, права, совместимость, раскрытые меню'],['07 · Тема и размеры','Светлая тема, минимальное окно, текст 16 и 18'],['08 · Карта сценариев','Путь от точки входа до подтверждённого результата']];
      rows.forEach(([a,b],i)=>{const y=178+i*92;rule(n,32,y,1256);heading(n,a,32,y+16,1256);caption(n,b,32,y+48,1256);});
      caption(n,'Статические редактируемые макеты · русский язык · искусственные данные\nПокрытие требований и поведение: COVERAGE.md и README.md',32,846,1256,'muted',64);
      return n;
    });
  }
  function arrangePages() {
    // Use each row's largest artboard; dialogs and review windows vary in size.
    // This replaces the old fixed-height grid, which would overlap taller forms.
    for(const p of Object.values(pages)) {
      if(p.name==='02 · Android') {counts[p.name]=p.children.length;continue;}
      const nodes=[...p.children];
      const columns=p.name==='03 · Диалоги'?3:2;
      const colWidth=Math.max(...nodes.map(n=>n.width),0)+80;
      let y=0;
      for(let i=0;i<nodes.length;i+=columns) {
        const row=nodes.slice(i,i+columns);
        row.forEach((n,j)=>{n.x=j*colWidth;n.y=y;});
        y+=Math.max(...row.map(n=>n.height))+80;
      }
      counts[p.name]=nodes.length;
    }
  }
}
