// A bounded subset of ECMA-402 in plain JavaScript: QuickJS ships without Intl and
// many applications stop at their first `new Intl.NumberFormat()`. Only the locales
// and time zones below are claimed; resolvedOptions() always reports what is used.
(zoneJSON => {
  'use strict';
  const LOCALES={
    'en-US':{group:',',decimal:'.',order:'mdy',hour12:true},
    'en-GB':{group:',',decimal:'.',order:'dmy',hour12:false},
    'en-CA':{group:',',decimal:'.',order:'ymd',hour12:true},
    vi:{group:'.',decimal:',',order:'dmy',hour12:false}
  };
  const EN={
    months:['January','February','March','April','May','June','July','August','September','October','November','December'],
    days:['Sunday','Monday','Tuesday','Wednesday','Thursday','Friday','Saturday'],
    month:(i,style)=>style==='long'?EN.months[i]:style==='narrow'?EN.months[i][0]:EN.months[i].slice(0,3),
    day:(i,style)=>style==='long'?EN.days[i]:style==='narrow'?EN.days[i][0]:EN.days[i].slice(0,3)
  };
  const VI={
    month:(i,style)=>style==='long'?`tháng ${i+1}`:style==='narrow'?String(i+1):`thg ${i+1}`,
    day:(i,style)=>style==='long'?['Chủ Nhật','Thứ Hai','Thứ Ba','Thứ Tư','Thứ Năm','Thứ Sáu','Thứ Bảy'][i]:i?`${style==='narrow'?'T':'Th '}${i+1}`:'CN'
  };
  // Keep the embedded data compact until the first named-zone query. No access
  // to files, native callbacks or the device's local time zone is needed.
  const parseData=JSON.parse;
  let zones;
  function zoneData(){
    if(!zones){
      const data=parseData(zoneJSON);
      const keys=Object.create(null);
      for(const name of Object.keys(data.names))keys[name.toLowerCase()]=name;
      for(const name of Object.keys(data.aliases))keys[name.toLowerCase()]=data.aliases[name];
      data.keys=keys;
      zones=data;zoneJSON=null;
    }
    return zones;
  }
  const SYMBOLS={USD:'$',EUR:'€',GBP:'£',JPY:'¥',VND:'₫',KRW:'₩',INR:'₹',CNY:'CN¥',TWD:'NT$',HKD:'HK$',AUD:'A$',CAD:'CA$',NZD:'NZ$',BRL:'R$',MXN:'MX$',ILS:'₪',PHP:'₱'};
  const WHOLE_CURRENCIES=new Set(['JPY','VND','KRW','CLP','ISK','XAF','XOF','XPF','PYG','UGX','RWF']);
  const NBSP=' ';

  function canonical(tag){
    if(typeof tag!=='string' && (typeof tag!=='object' || tag===null))throw new TypeError('Language ID should be string or object.');
    tag=String(tag);
    if(tag.length>128 || !/^[a-z]{2,8}(-[a-z0-9]{1,8})*$/i.test(tag))throw new RangeError(`Incorrect locale information provided: ${tag.slice(0,64)}`);
    let extension=false;
    return tag.split('-').map((part,index)=>{
      if(index===0)return part.toLowerCase();
      if(part.length===1)extension=true;
      if(extension)return part.toLowerCase();
      if(part.length===2)return part.toUpperCase();
      if(part.length===4 && /^[a-z]+$/i.test(part))return part[0].toUpperCase()+part.slice(1).toLowerCase();
      return part.toLowerCase();
    }).join('-');
  }
  function canonicalList(locales){
    if(locales===undefined)return [];
    const list=typeof locales==='string' || locales instanceof Locale?[locales]:Array.from(Object(locales)).slice(0,64);
    return [...new Set(list.map(canonical))];
  }
  function match(tag){
    const [language,...rest]=tag.split('-');
    if(language==='vi')return 'vi';
    if(language!=='en')return null;
    const region=rest.find(part=>/^[A-Z]{2}$/.test(part));
    return region==='CA'?'en-CA':region && region!=='US'?'en-GB':'en-US';
  }
  const resolve=locales=>{
    for(const tag of canonicalList(locales)){const found=match(tag);if(found)return found;}
    return 'en-US';
  };
  const supported=locales=>canonicalList(locales).filter(tag=>match(tag));
  const options=value=>{
    if(value===undefined)return {};
    if(value===null)throw new TypeError('Cannot convert null to object');
    return Object(value);
  };
  function choice(value,name,allowed,fallback){
    value=value[name];
    if(value===undefined)return fallback;
    value=String(value);
    if(!allowed.includes(value))throw new RangeError(`Value ${value.slice(0,64)} out of range for Intl options property ${name}`);
    return value;
  }
  function digits(value,name,low,high,fallback){
    value=value[name];
    if(value===undefined)return fallback;
    value=Number(value);
    if(!(value>=low && value<=high))throw new RangeError(`${name} value is out of range.`);
    return Math.floor(value);
  }
  const define=(constructor,name)=>{
    Object.defineProperty(constructor,'supportedLocalesOf',{value:function supportedLocalesOf(locales){return supported(locales);},writable:true,configurable:true});
    Object.defineProperty(constructor.prototype,Symbol.toStringTag,{value:`Intl.${name}`,configurable:true});
  };
  const join=parts=>parts.map(part=>part.value).join('');

  // Display names follow the formatting locales. Unknown but well-formed
  // codes use the caller's fallback, never a fabricated translation.
  const labels={
    language:{
      en:['English','Tiếng Anh'],vi:['Vietnamese','Tiếng Việt'],es:['Spanish','Tiếng Tây Ban Nha'],
      fr:['French','Tiếng Pháp'],de:['German','Tiếng Đức'],it:['Italian','Tiếng Ý'],
      pt:['Portuguese','Tiếng Bồ Đào Nha'],ja:['Japanese','Tiếng Nhật'],ko:['Korean','Tiếng Hàn'],
      zh:['Chinese','Tiếng Trung'],th:['Thai','Tiếng Thái'],id:['Indonesian','Tiếng Indonesia'],
      ms:['Malay','Tiếng Mã Lai'],hi:['Hindi','Tiếng Hindi'],ar:['Arabic','Tiếng Ả Rập'],
      ru:['Russian','Tiếng Nga'],uk:['Ukrainian','Tiếng Ukraina'],nl:['Dutch','Tiếng Hà Lan'],
      pl:['Polish','Tiếng Ba Lan'],sv:['Swedish','Tiếng Thụy Điển'],da:['Danish','Tiếng Đan Mạch'],
      fi:['Finnish','Tiếng Phần Lan'],tr:['Turkish','Tiếng Thổ Nhĩ Kỳ'],cs:['Czech','Tiếng Séc'],
      'en-US':['American English','Tiếng Anh (Mỹ)'],'en-CA':['Canadian English','Tiếng Anh (Canada)'],'en-GB':['British English','Tiếng Anh (Anh)'],
      'zh-Hans':['Simplified Chinese','Tiếng Trung giản thể'],'zh-Hant':['Traditional Chinese','Tiếng Trung phồn thể'],
      'pt-BR':['Brazilian Portuguese','Tiếng Bồ Đào Nha (Brazil)'],
    },
    region:{
      US:['United States','Hoa Kỳ'],GB:['United Kingdom','Vương quốc Anh'],VN:['Vietnam','Việt Nam'],
      CA:['Canada','Canada'],MX:['Mexico','Mexico'],BR:['Brazil','Brazil'],AR:['Argentina','Argentina'],
      ES:['Spain','Tây Ban Nha'],FR:['France','Pháp'],IT:['Italy','Ý'],DE:['Germany','Đức'],
      NL:['Netherlands','Hà Lan'],BE:['Belgium','Bỉ'],CH:['Switzerland','Thụy Sĩ'],PT:['Portugal','Bồ Đào Nha'],
      UA:['Ukraine','Ukraina'],RU:['Russia','Nga'],PL:['Poland','Ba Lan'],SE:['Sweden','Thụy Điển'],
      IN:['India','Ấn Độ'],CN:['China','Trung Quốc'],JP:['Japan','Nhật Bản'],KR:['South Korea','Hàn Quốc'],
      SG:['Singapore','Singapore'],MY:['Malaysia','Malaysia'],TH:['Thailand','Thái Lan'],ID:['Indonesia','Indonesia'],
      PH:['Philippines','Philippines'],TW:['Taiwan','Đài Loan'],HK:['Hong Kong SAR China','Đặc khu Hành chính Hồng Kông, Trung Quốc'],
      AU:['Australia','Australia'],NZ:['New Zealand','New Zealand'],EU:['European Union','Liên minh Châu Âu'],
      '001':['world','Thế giới'],'142':['Asia','Châu Á'],'150':['Europe','Châu Âu'],
    },
    currency:{
      USD:['US Dollar','Đô la Mỹ'],EUR:['Euro','Euro'],GBP:['British Pound','Bảng Anh'],
      VND:['Vietnamese Dong','Đồng Việt Nam'],JPY:['Japanese Yen','Yên Nhật'],CNY:['Chinese Yuan','Nhân dân tệ'],
      KRW:['South Korean Won','Won Hàn Quốc'],INR:['Indian Rupee','Rupee Ấn Độ'],
    },
    script:{Latn:['Latin','Chữ La tinh'],Cyrl:['Cyrillic','Chữ Kirin'],Hans:['Simplified','Giản thể'],
      Hant:['Traditional','Phồn thể'],Arab:['Arabic','Chữ Ả Rập'],Jpan:['Japanese','Chữ Nhật']},
    calendar:{gregory:['Gregorian Calendar','Lịch Gregory'],buddhist:['Buddhist Calendar','Phật lịch'],iso8601:['ISO-8601 Calendar','Lịch ISO-8601']},
    dateTimeField:{year:['year','năm'],month:['month','tháng'],day:['day','ngày'],hour:['hour','giờ'],
      minute:['minute','phút'],second:['second','giây'],era:['era','thời đại'],quarter:['quarter','quý'],
      weekOfYear:['week','tuần'],weekday:['day of the week','ngày trong tuần'],dayPeriod:['AM/PM','SA/CH'],timeZoneName:['time zone','múi giờ']},
  };
  class DisplayNames{
    #options;
    constructor(locales,settings){
      const locale=resolve(locales),opts=options(settings);
      choice(opts,'localeMatcher',['lookup','best fit'],'best fit');
      const style=choice(opts,'style',['long','short','narrow'],'long');
      const type=choice(opts,'type',Object.keys(labels));
      if(!type)throw new TypeError('DisplayNames requires a type');
      const fallback=choice(opts,'fallback',['code','none'],'code');
      const languageDisplay=choice(opts,'languageDisplay',['dialect','standard'],'dialect');
      this.#options={locale,style,type,fallback};
      if(type==='language')this.#options.languageDisplay=languageDisplay;
    }
    resolvedOptions(){return {...this.#options};}
    of(code){
      const {locale,style,type,fallback,languageDisplay}=this.#options;
      if(typeof code==='symbol')throw new TypeError('Invalid display code');
      const value=String(code),index=locale==='vi'?1:0;
      const lookup=(category,key)=>Object.hasOwn(labels[category],key)?labels[category][key][index]:undefined;
      const invalid=()=>{throw new RangeError('Invalid display code');};
      if(value.length>128)invalid();
      let key=value;
      if(type==='language'){
        key=canonical(value);
        if(!/^[a-z]{2,3}(?:-[A-Z][a-z]{3})?(?:-(?:[A-Z]{2}|\d{3}))?$/.test(key))invalid();
        const name=languageDisplay==='dialect'?lookup(type,key):undefined;
        if(name!==undefined)return name;
        const [language,...parts]=key.split('-'),main=lookup('language',language);
        if(main){
          const details=parts.map(part=>lookup(part.length===4?'script':'region',part));
          if(!details.length)return main;
          if(details.every(Boolean))return main+' ('+details.join(', ')+')';
        }
        return fallback==='code'?key:undefined;
      }
      if(type==='region'){
        if(!/^(?:[a-z]{2}|\d{3})$/i.test(value))invalid();
        key=value.toUpperCase();
        if(style!=='long' && index===0 && (key==='US'||key==='GB'))return key==='GB'?'UK':'US';
      }else if(type==='currency'){
        if(!/^[a-z]{3}$/i.test(value))invalid();
        key=value.toUpperCase();
      }else if(type==='script'){
        if(!/^[a-z]{4}$/i.test(value))invalid();
        key=value[0].toUpperCase()+value.slice(1).toLowerCase();
      }else if(type==='calendar'){
        if(!/^[a-z0-9]{3,8}(?:-[a-z0-9]{3,8})*$/i.test(value))invalid();
        key=value.toLowerCase();
      }else if(!Object.hasOwn(labels.dateTimeField,value))invalid();
      return lookup(type,key)??(fallback==='code'?key:undefined);
    }
  }
  define(DisplayNames,'DisplayNames');

  const rightToLeft=new Set(['Arab','Hebr','Syrc','Thaa','Nkoo','Adlm','Samr','Mand','Rohg']);
  const likely={__proto__:null,
    ar:'Arab-EG',bg:'Cyrl-BG',bn:'Beng-BD',ca:'Latn-ES',cs:'Latn-CZ',da:'Latn-DK',de:'Latn-DE',dv:'Thaa-MV',el:'Grek-GR',en:'Latn-US',
    es:'Latn-ES',et:'Latn-EE',fa:'Arab-IR',fi:'Latn-FI',fil:'Latn-PH',fr:'Latn-FR',he:'Hebr-IL',hi:'Deva-IN',hr:'Latn-HR',hu:'Latn-HU',
    id:'Latn-ID',it:'Latn-IT',ja:'Jpan-JP',km:'Khmr-KH',ko:'Kore-KR',lo:'Laoo-LA',lt:'Latn-LT',lv:'Latn-LV',ms:'Latn-MY',my:'Mymr-MM',
    nb:'Latn-NO',nl:'Latn-NL',no:'Latn-NO',pl:'Latn-PL',ps:'Arab-AF',pt:'Latn-BR',ro:'Latn-RO',ru:'Cyrl-RU',sk:'Latn-SK',sl:'Latn-SI',
    sr:'Cyrl-RS',sv:'Latn-SE',ta:'Taml-IN',th:'Thai-TH',tr:'Latn-TR',ug:'Arab-CN',uk:'Cyrl-UA',ur:'Arab-PK',vi:'Latn-VN',yi:'Hebr-UA',
    zh:'Hans-CN','zh-Hant':'Hant-TW','zh-TW':'Hant-TW','zh-HK':'Hant-HK','zh-MO':'Hant-MO'};
  class Locale{
    #tag;
    constructor(tag,settings){
      let value=canonical(tag);
      const extra=options(settings);
      if(extra.region!==undefined)value=canonical(`${value.split('-')[0]}-${extra.region}`);
      this.#tag=value;
    }
    get baseName(){return this.#tag.split(/-[a-z0-9]-/)[0];}
    get language(){return this.#tag.split('-')[0];}
    get script(){return this.baseName.split('-').slice(1).find(part=>/^[A-Z][a-z]{3}$/.test(part));}
    get region(){return this.baseName.split('-').slice(1).find(part=>/^([A-Z]{2}|\d{3})$/.test(part));}
    toString(){return this.#tag;}
    // The likely script and region of a language; one that is not listed stays as it is.
    maximize(){
      const {language,script,region}=this,known=likely[`${language}-${script??region}`]??likely[language];
      if(!known)return new Locale(this.#tag);
      const [likelyScript,likelyRegion]=known.split('-');
      return new Locale([language,script??likelyScript,region??likelyRegion].join('-')+this.#tag.slice(this.baseName.length));
    }
    minimize(){
      const {language,script,region}=this.maximize(),full=[language,script,region].join('-'),rest=this.#tag.slice(this.baseName.length);
      if(!script || !region)return new Locale(this.#tag);
      for(const short of [language,`${language}-${region}`,`${language}-${script}`])
        if(new Locale(short).maximize().baseName===full)return new Locale(short+rest);
      return new Locale(full+rest);
    }
    getTextInfo(){return {direction:rightToLeft.has(this.maximize().script)?'rtl':'ltr'};}
    get textInfo(){return this.getTextInfo();}
  }
  Object.defineProperty(Locale.prototype,Symbol.toStringTag,{value:'Intl.Locale',configurable:true});

  // Rounding works on the shortest decimal text, as ICU does: 1.005 becomes 1.01.
  // Returns the digits and how many of them follow the decimal point.
  function decimal(magnitude){
    const [mantissa,exponent='0']=String(magnitude).split('e'),[whole,fraction='']=mantissa.split('.');
    const scale=fraction.length-Number(exponent);
    return scale<0?[whole+fraction+'0'.repeat(-scale),0]:[(whole+fraction).padStart(scale+1,'0'),scale];
  }
  function fixed(magnitude,places){
    let [digits,scale]=decimal(magnitude);
    if(scale>places){
      const cut=digits.length-(scale-places);
      digits=String(BigInt(digits.slice(0,cut) || '0')+(digits[cut]>='5'?1n:0n));
    }else digits+='0'.repeat(places-scale);
    digits=digits.padStart(places+1,'0');
    return places?`${digits.slice(0,-places)}.${digits.slice(-places)}`:digits;
  }
  function significant(magnitude,minimum,maximum){
    const places=number=>{
      const [digits,scale]=decimal(number),first=digits.search(/[1-9]/);
      return first<0?0:first-(digits.length-scale-1);
    };
    const keep=maximum-1+places(magnitude);
    let text;
    if(keep>=0)text=fixed(magnitude,keep);
    else{
      const [all,scale]=decimal(magnitude),digits=all.slice(0,all.length-scale),cut=digits.length+keep;
      text=String(BigInt(digits.slice(0,cut))+(digits[cut]>='5'?1n:0n))+'0'.repeat(-keep);
    }
    return trim(text,Math.max(0,minimum-1+places(text)));
  }
  const trim=(text,minimum)=>{
    let [whole,fraction='']=text.split('.');
    while(fraction.length>minimum && fraction.endsWith('0'))fraction=fraction.slice(0,-1);
    return fraction?`${whole}.${fraction}`:whole;
  };

  class NumberFormat{
    #o;#bound;
    constructor(locales,settings){
      const s=options(settings),locale=resolve(locales);
      const style=choice(s,'style',['decimal','percent','currency','unit'],'decimal');
      let currency=s.currency;
      if(currency!==undefined){
        currency=String(currency).toUpperCase();
        if(!/^[A-Z]{3}$/.test(currency))throw new RangeError('Invalid currency code');
      }else if(style==='currency')throw new TypeError('Currency code is required with currency style.');
      if(style==='unit' && s.unit===undefined)throw new TypeError('Unit is required with unit style.');
      const notation=choice(s,'notation',['standard','scientific','engineering','compact'],'standard');
      const natural=style==='currency'?(WHOLE_CURRENCIES.has(currency)?0:2):0;
      const low=digits(s,'minimumFractionDigits',0,100,undefined),high=digits(s,'maximumFractionDigits',0,100,undefined);
      if(low!==undefined && high!==undefined && low>high)throw new RangeError('maximumFractionDigits value is out of range.');
      const compact=notation==='compact';
      const defaultHigh=compact?0:style==='decimal' || style==='unit'?3:natural;
      const minimum=low??Math.min(compact?0:natural,high??Infinity),maximum=high??Math.max(minimum,defaultHigh);
      const hasSignificant=s.minimumSignificantDigits!==undefined || s.maximumSignificantDigits!==undefined;
      const minSig=hasSignificant?digits(s,'minimumSignificantDigits',1,21,1):undefined;
      const maxSig=hasSignificant?digits(s,'maximumSignificantDigits',minSig,21,21):undefined;
      let grouping=s.useGrouping;
      if(grouping===undefined)grouping=compact?'min2':'auto';
      else if(grouping==='false' || !grouping)grouping=false;
      else if(grouping===true || grouping==='true')grouping='always';
      this.#o={locale,numberingSystem:'latn',style,currency:style==='currency'?currency:undefined,
        currencyDisplay:style==='currency'?choice(s,'currencyDisplay',['code','symbol','narrowSymbol','name'],'symbol'):undefined,
        currencySign:style==='currency'?choice(s,'currencySign',['standard','accounting'],'standard'):undefined,
        unit:style==='unit'?String(s.unit).slice(0,64):undefined,
        unitDisplay:style==='unit'?choice(s,'unitDisplay',['short','narrow','long'],'short'):undefined,
        minimumIntegerDigits:digits(s,'minimumIntegerDigits',1,21,1),
        minimumFractionDigits:hasSignificant?undefined:Math.min(minimum,100),maximumFractionDigits:hasSignificant?undefined:Math.min(maximum,100),
        minimumSignificantDigits:minSig,maximumSignificantDigits:maxSig,useGrouping:grouping,notation,
        compactDisplay:compact?choice(s,'compactDisplay',['short','long'],'short'):undefined,
        signDisplay:choice(s,'signDisplay',['auto','never','always','exceptZero','negative'],'auto'),
        fraction:s.minimumFractionDigits!==undefined || s.maximumFractionDigits!==undefined};
      this.#bound=value=>join(this.#parts(value));
    }
    get format(){return this.#bound;}
    formatToParts(value){return this.#parts(value);}
    formatRange(from,to){return `${this.#bound(from)} – ${this.#bound(to)}`;}
    resolvedOptions(){
      const {fraction,...result}=this.#o;
      for(const key of Object.keys(result))if(result[key]===undefined)delete result[key];
      return result;
    }
    #round(magnitude){
      const o=this.#o;
      if(o.maximumSignificantDigits)return significant(magnitude,o.minimumSignificantDigits,o.maximumSignificantDigits);
      // Compact numbers keep two significant digits unless fraction digits were requested.
      if(o.notation==='compact' && !o.fraction)return Number(magnitude)<100?significant(magnitude,1,2):fixed(magnitude,0);
      return trim(fixed(magnitude,o.maximumFractionDigits),o.minimumFractionDigits);
    }
    #parts(value){
      const o=this.#o,data=LOCALES[o.locale],vi=o.locale==='vi';
      if(typeof value!=='bigint'){
        if(typeof value==='string' && /^\s*[+-]?\d{16,}\s*$/.test(value))value=BigInt(value.trim());
        else value=Number(value);
      }
      const big=typeof value==='bigint',negative=big?value<0n:value<0 || Object.is(value,-0);
      let magnitude=big?(negative?-value:value):Math.abs(value);
      const number=[];let suffix='';
      if(!big && Number.isNaN(value))number.push({type:'nan',value:'NaN'});
      else if(!big && !Number.isFinite(value))number.push({type:'infinity',value:'∞'});
      else{
        if(o.style==='percent')magnitude=big?magnitude*100n:Number((magnitude*100).toPrecision(15));
        let text;
        if(o.notation==='compact'){
          const scales=vi?['',' N',' Tr',' T']:['','K','M','B','T'],names=vi?['',' nghìn',' triệu',' tỷ']:['',' thousand',' million',' billion',' trillion'];
          let scale=0,scaled=Number(magnitude);
          while(scaled>=1000 && scale<scales.length-1){scaled/=1000;scale++;}
          text=this.#round(scaled);
          if(Number(text)>=1000 && scale<scales.length-1){scale++;text=this.#round(scaled/1000);}
          suffix=(o.compactDisplay==='long'?names:scales)[scale].replace(' ',NBSP);
        }else if(o.notation==='standard')text=this.#round(magnitude);
        else{
          let power=Number(magnitude)===0?0:Math.floor(Math.log10(Number(magnitude)));
          if(o.notation==='engineering')power=Math.floor(power/3)*3;
          text=this.#round(Number(magnitude)/10**power);suffix=`E${power}`;
        }
        let [whole,fraction]=text.split('.');
        whole=whole.padStart(o.minimumIntegerDigits,'0');
        const grouped=o.useGrouping && !(o.useGrouping==='min2' && whole.length<5);
        const groups=grouped?whole.replace(/\B(?=(\d{3})+$)/g,' ').split(' '):[whole];
        groups.forEach((group,index)=>{if(index)number.push({type:'group',value:data.group});number.push({type:'integer',value:group});});
        if(fraction)number.push({type:'decimal',value:data.decimal},{type:'fraction',value:fraction});
        if(suffix)number.push({type:o.notation==='compact'?'compact':'exponentInteger',value:suffix});
      }
      const zero=number.every(part=>!/[1-9∞]/.test(part.value) || part.type==='nan');
      const minus=negative && o.signDisplay!=='never' && !(zero && (o.signDisplay==='exceptZero' || o.signDisplay==='negative'));
      const plus=!negative && (o.signDisplay==='always' || o.signDisplay==='exceptZero' && !zero);
      const accounting=minus && o.currencySign==='accounting' && !vi;
      const sign=accounting?[{type:'literal',value:'('}]:minus?[{type:'minusSign',value:'-'}]:plus?[{type:'plusSign',value:'+'}]:[];
      const end=accounting?[{type:'literal',value:')'}]:[];
      if(o.style==='percent')return [...sign,...number,{type:'percentSign',value:'%'}];
      if(o.style==='unit'){
        const short={kilometer:'km',meter:'m',centimeter:'cm',kilogram:'kg',gram:'g',celsius:'°C',percent:'%',byte:'byte',kilobyte:'kB',megabyte:'MB',gigabyte:'GB',second:'sec',minute:'min',hour:'hr',day:'day'}[o.unit]??o.unit;
        const tight=/^[°%]/.test(short),plural=short===o.unit && number.length!==1 || short===o.unit && number[0].value!=='1';
        const name=o.unitDisplay==='long' || short===o.unit?o.unit+(plural && !vi?'s':''):short;
        return [...sign,...number,...(tight && o.unitDisplay!=='long'?[]:[{type:'literal',value:' '}]),{type:'unit',value:name}];
      }
      if(o.style!=='currency')return [...sign,...number];
      if(o.currencyDisplay==='name')return [...sign,...number,{type:'literal',value:' '},{type:'currency',value:o.currency}];
      const symbol=o.currencyDisplay==='code'?o.currency:o.currency==='USD' && o.locale!=='en-US' && o.currencyDisplay==='symbol'?'US$':o.currencyDisplay==='narrowSymbol'?(SYMBOLS[o.currency]??o.currency).replace(/^[A-Z]+(?=[^A-Z])/,''):SYMBOLS[o.currency]??o.currency;
      const unit={type:'currency',value:symbol};
      if(vi)return [...sign,...number,{type:'literal',value:NBSP},unit];
      return [...sign,unit,...(/[A-Z]$/.test(symbol)?[{type:'literal',value:NBSP}]:[]),...number,...end];
    }
  }
  define(NumberFormat,'NumberFormat');

  function zoneOffset(name){
    if(/^(?:UTC|GMT|Etc\/(?:UTC|GMT))$/i.test(name))return ['UTC',0];
    const offset=/^([+-])(\d{2}):?(\d{2})?$/.exec(name);
    if(offset && Number(offset[2])<24 && Number(offset[3]??0)<60){
      const minutes=Number(offset[2])*60+Number(offset[3]??0);
      return [`${minutes && offset[1]==='-'?'-':'+'}${offset[2]}:${offset[3]??'00'}`,(offset[1]==='-'?-minutes:minutes)*60];
    }
    if(name.length<=64){
      const data=zoneData(),known=data.keys[name.toLowerCase()];
      if(known==='Etc/UTC' || known==='Etc/GMT')return ['UTC',0];
      if(known)return [known,data.names[known]];
    }
    throw new RangeError(`Invalid time zone specified: ${name.slice(0,64)}`);
  }
  function offsetAt(zone,time){
    if(typeof zone==='number')return [zone,undefined];
    const year=new Date(time).getUTCFullYear();
    if(!(year>=zones.start && year<zones.end))throw new RangeError('Date outside time zone table');
    // A block contains the initial record, then [UTC second, record] pairs.
    // Select with the UTC instant, even during the repeated local clock hour.
    const block=zones.blocks[zone[Math.floor((year-zones.start)/zones.step)]];
    let at=0;
    while(at+1<block.length && time>=block[at+1]*1000)at+=2;
    return zones.records[block[at]];
  }
  const DATE_FIELDS=['weekday','year','month','day'],TIME_FIELDS=['dayPeriod','hour','minute','second','fractionalSecondDigits'];
  class DateTimeFormat{
    #o;#offset;#bound;
    constructor(locales,settings,defaults='date'){
      const s=options(settings),locale=resolve(locales),data=LOCALES[locale];
      const [timeZone,offset]=zoneOffset(s.timeZone===undefined?'UTC':String(s.timeZone));
      const styles=['full','long','medium','short'],text=['narrow','short','long'],size=['numeric','2-digit'];
      const dateStyle=choice(s,'dateStyle',styles,undefined),timeStyle=choice(s,'timeStyle',styles,undefined);
      const f={weekday:choice(s,'weekday',text,undefined),era:choice(s,'era',text,undefined),year:choice(s,'year',size,undefined),
        month:choice(s,'month',[...size,...text],undefined),day:choice(s,'day',size,undefined),dayPeriod:choice(s,'dayPeriod',text,undefined),
        hour:choice(s,'hour',size,undefined),minute:choice(s,'minute',size,undefined),second:choice(s,'second',size,undefined),
        fractionalSecondDigits:digits(s,'fractionalSecondDigits',1,3,undefined),
        timeZoneName:choice(s,'timeZoneName',['short','long','shortOffset','longOffset','shortGeneric','longGeneric'],undefined)};
      const explicit=[...DATE_FIELDS,...TIME_FIELDS].some(key=>f[key]!==undefined);
      if(dateStyle || timeStyle){
        if(explicit || f.timeZoneName)throw new TypeError('Cannot combine dateStyle or timeStyle with individual fields.');
        if(dateStyle){
          const compact=dateStyle==='short' && (locale==='en-US' || locale==='vi');
          f.year=compact?'2-digit':'numeric';f.day=dateStyle==='short' && !compact?'2-digit':'numeric';
          f.month=dateStyle==='short'?(compact?'numeric':'2-digit'):dateStyle==='medium'?'short':'long';
          if(dateStyle==='full')f.weekday='long';
        }
        if(timeStyle){
          f.hour='numeric';f.minute='2-digit';
          if(timeStyle!=='short')f.second='2-digit';
          if(timeStyle==='full' || timeStyle==='long')f.timeZoneName='short';
        }
      }else if(!explicit){
        if(defaults!=='time')f.year=f.month=f.day='numeric';
        if(defaults!=='date'){f.hour='numeric';f.minute=f.second='2-digit';}
      }
      let hourCycle;
      if(f.hour){
        const cycle=choice(s,'hourCycle',['h11','h12','h23','h24'],undefined);
        hourCycle=s.hour12!==undefined?(s.hour12?'h12':'h23'):cycle??(data.hour12?'h12':'h23');
      }
      this.#offset=offset;
      this.#o={locale,calendar:'gregory',numberingSystem:'latn',timeZone,hourCycle,hour12:hourCycle?hourCycle==='h12' || hourCycle==='h11':undefined,...f,dateStyle,timeStyle};
      this.#bound=value=>join(this.#parts(value));
    }
    get format(){return this.#bound;}
    formatToParts(value){return this.#parts(value);}
    formatRange(from,to){
      const a=this.#bound(from),b=this.#bound(to);
      return a===b?a:`${a} – ${b}`;
    }
    formatRangeToParts(from,to){
      return [...this.#parts(from).map(part=>({...part,source:'startRange'})),{type:'literal',value:' – ',source:'shared'},...this.#parts(to).map(part=>({...part,source:'endRange'}))];
    }
    resolvedOptions(){
      const result={...this.#o};
      if(result.dateStyle || result.timeStyle)for(const key of [...DATE_FIELDS,...TIME_FIELDS,'timeZoneName'])delete result[key];
      for(const key of Object.keys(result))if(result[key]===undefined)delete result[key];
      return result;
    }
    #parts(value){
      const o=this.#o,vi=o.locale==='vi',words=vi?VI:EN;
      const time=value===undefined?Date.now():Number(value);
      const [offset,abbreviation]=offsetAt(this.#offset,time);
      const date=new Date(time+offset*1000);
      if(!Number.isFinite(date.getTime()))throw new RangeError('Invalid time value');
      const pad=(number,style)=>style==='2-digit'?String(number).padStart(2,'0').slice(-2):String(number);
      const parts=[],literal=text=>{if(text)parts.push({type:'literal',value:text});};
      const monthIndex=date.getUTCMonth(),named=['narrow','short','long'].includes(o.month);
      const order=LOCALES[o.locale].order;
      const allNumeric=!named && ((o.locale==='en-GB' && o.day && o.month && o.year)
        || (order==='ymd' && o.month && (o.day || o.year)));
      const weekday=o.weekday && {type:'weekday',value:words.day(date.getUTCDay(),o.weekday)};
      const day=o.day && {type:'day',value:pad(date.getUTCDate(),allNumeric?'2-digit':o.day)};
      const month=o.month && {type:'month',value:named?words.month(monthIndex,o.month):pad(monthIndex+1,allNumeric?'2-digit':o.month)};
      const year=o.year && {type:'year',value:pad(date.getUTCFullYear(),o.year)};
      const push=(items,separators)=>items.forEach((item,index)=>{
        if(!item)return;
        if(parts.length)literal(typeof separators==='function'?separators(item,index):separators);
        parts.push(item);
      });
      if(named && order!=='dmy')push([weekday,month,day,year],item=>item===year?(day?', ':' '):item===month?', ':' ');
      else if(named)push([weekday,day,month,year],item=>item===year && vi?(day?', ':' năm '):weekday && parts.length===1?(vi?', ':' '):' ');
      else if(order==='ymd')push([weekday,year,month,day],()=>weekday && parts.length===1?', ':'-');
      else if(order==='mdy')push([weekday,month,day,year],()=>weekday && parts.length===1?', ':'/');
      else push([weekday,day,month,year],()=>weekday && parts.length===1?', ':'/');
      if(o.hour || o.minute || o.second || o.fractionalSecondDigits){
        if(parts.length)literal((o.dateStyle==='full' || o.dateStyle==='long')?(vi?' lúc ':' at '):vi && !o.dateStyle?' ':', ');
        const raw=date.getUTCHours(),start=parts.length;
        const hour=o.hourCycle==='h12'?raw%12 || 12:o.hourCycle==='h11'?raw%12:o.hourCycle==='h24'?raw || 24:raw;
        const clock=(type,text)=>{if(parts.length>start)literal(':');parts.push({type,value:text});};
        if(o.hour)clock('hour',pad(hour,o.hour==='2-digit' || !o.hour12?'2-digit':'numeric'));
        if(o.minute)clock('minute',o.hour || o.second?pad(date.getUTCMinutes(),'2-digit'):pad(date.getUTCMinutes(),o.minute));
        if(o.second)clock('second',o.minute?pad(date.getUTCSeconds(),'2-digit'):pad(date.getUTCSeconds(),o.second));
        if(o.fractionalSecondDigits){
          if(parts.length>start)literal(LOCALES[o.locale].decimal);
          parts.push({type:'fractionalSecond',value:String(date.getUTCMilliseconds()).padStart(3,'0').slice(0,o.fractionalSecondDigits)});
        }
        if(o.hour && o.hour12){literal(' ');parts.push({type:'dayPeriod',value:vi?(raw<12?'SA':'CH'):o.locale==='en-GB'?(raw<12?'am':'pm'):o.locale==='en-CA'?(raw<12?'a.m.':'p.m.'):raw<12?'AM':'PM'});}
      }
      if(vi && o.dateStyle!=='full' && o.dateStyle!=='long'){
        const at=parts.findIndex(part=>part.type==='hour' || part.type==='minute' || part.type==='second');
        if(at>0){const clock=parts.splice(at);parts.pop();parts.unshift(...clock,{type:'literal',value:' '});}
      }
      if(o.timeZoneName){
        if(parts.length)literal(parts.some(part=>part.type==='hour' || part.type==='minute')?' ':', ');
        const minutes=Math.floor(Math.abs(offset)/60),hours=Math.floor(minutes/60),rest=minutes%60,long=o.timeZoneName==='longOffset';
        const short=o.timeZoneName==='short' && /^[A-Z]{2,6}$/.test(abbreviation);
        const name=short?abbreviation:offset===0?(o.timeZoneName.endsWith('Offset')?'GMT':o.timeZoneName==='long'?'Coordinated Universal Time':'UTC')
          :`GMT${offset<0?'-':'+'}${long?String(hours).padStart(2,'0'):hours}${rest || long?':'+String(rest).padStart(2,'0'):''}`;
        parts.push({type:'timeZoneName',value:name});
      }
      return parts;
    }
  }
  define(DateTimeFormat,'DateTimeFormat');

  class PluralRules{
    #locale;#type;#format;
    constructor(locales,settings){
      const s=options(settings);
      this.#locale=resolve(locales);this.#type=choice(s,'type',['cardinal','ordinal'],'cardinal');
      this.#format=new NumberFormat(this.#locale,{minimumIntegerDigits:s.minimumIntegerDigits,minimumFractionDigits:s.minimumFractionDigits,maximumFractionDigits:s.maximumFractionDigits,minimumSignificantDigits:s.minimumSignificantDigits,maximumSignificantDigits:s.maximumSignificantDigits});
    }
    select(value){
      const number=Math.abs(Number(value));
      if(this.#locale==='vi')return this.#type==='ordinal' && number===1?'one':'other';
      if(this.#type==='cardinal')return number===1 && !this.#format.formatToParts(number).some(part=>part.type==='fraction')?'one':'other';
      const ten=number%10,hundred=number%100;
      return ten===1 && hundred!==11?'one':ten===2 && hundred!==12?'two':ten===3 && hundred!==13?'few':'other';
    }
    resolvedOptions(){
      const pluralCategories=this.#type==='cardinal'?(this.#locale==='vi'?['other']:['one','other']):this.#locale==='vi'?['one','other']:['few','one','two','other'];
      return {locale:this.#locale,type:this.#type,pluralCategories};
    }
  }
  define(PluralRules,'PluralRules');

  const UNITS=['second','minute','hour','day','week','month','quarter','year'];
  const VI_UNITS={second:'giây',minute:'phút',hour:'giờ',day:'ngày',week:'tuần',month:'tháng',quarter:'quý',year:'năm'};
  const SHORT_UNITS={second:'sec.',minute:'min.',hour:'hr.',day:'day',week:'wk.',month:'mo.',quarter:'qtr.',year:'yr.'};
  const NEAR={
    en:{day:['yesterday','today','tomorrow'],second:[null,'now',null]},
    vi:{day:['hôm qua','hôm nay','ngày mai'],second:[null,'bây giờ',null]}
  };
  class RelativeTimeFormat{
    #o;#number;
    constructor(locales,settings){
      const s=options(settings);
      this.#o={locale:resolve(locales),style:choice(s,'style',['long','short','narrow'],'long'),numeric:choice(s,'numeric',['always','auto'],'always'),numberingSystem:'latn'};
      this.#number=new NumberFormat(this.#o.locale);
    }
    formatToParts(value,unit){
      value=Number(value);unit=String(unit).replace(/s$/,'');
      if(!UNITS.includes(unit))throw new RangeError(`Invalid unit argument for format() '${unit.slice(0,64)}'`);
      if(!Number.isFinite(value))throw new RangeError('Invalid relative time value');
      const vi=this.#o.locale==='vi';
      if(this.#o.numeric==='auto'){
        const near=NEAR[vi?'vi':'en'][unit]?.[value+1]
          ??(Math.abs(value)<=1 && Number.isInteger(value) && !['second','minute','hour','day'].includes(unit) && !vi?`${['last','this','next'][value+1]} ${unit}`:null);
        if(near)return [{type:'literal',value:near}];
      }
      const past=value<0 || Object.is(value,-0),amount=Math.abs(value);
      const number=this.#number.formatToParts(amount).map(part=>({...part,unit}));
      const name=vi?VI_UNITS[unit]:this.#o.style==='long'?unit+(amount===1?'':'s'):SHORT_UNITS[unit]+(unit==='day' && amount!==1?'s':'');
      const before=past?'':vi?'sau ':'in ',after=` ${name}${past?(vi?' trước':' ago'):''}`;
      return [...(before?[{type:'literal',value:before}]:[]),...number,{type:'literal',value:after}];
    }
    format(value,unit){return join(this.formatToParts(value,unit));}
    resolvedOptions(){return {...this.#o};}
  }
  define(RelativeTimeFormat,'RelativeTimeFormat');

  class ListFormat{
    #o;
    constructor(locales,settings){
      const s=options(settings);
      this.#o={locale:resolve(locales),type:choice(s,'type',['conjunction','disjunction','unit'],'conjunction'),style:choice(s,'style',['long','short','narrow'],'long')};
    }
    formatToParts(list){
      const items=list===undefined?[]:Array.from(list);
      if(items.some(item=>typeof item!=='string'))throw new TypeError('Iterable yielded a non-string value');
      const {locale,type,style}=this.#o,vi=locale==='vi';
      const word=type==='unit'?'':vi?(type==='conjunction'?'và':'hoặc'):type==='disjunction'?'or':style==='long'?'and':'&';
      const serial=items.length>2 && locale==='en-US';
      const last=word?`${serial?',':''} ${word} `:', ';
      return items.flatMap((value,index)=>[...(index?[{type:'literal',value:index===items.length-1?last:', '}]:[]),{type:'element',value}]);
    }
    format(list){return join(this.formatToParts(list));}
    resolvedOptions(){return {...this.#o};}
  }
  define(ListFormat,'ListFormat');

  // What a reader calls one letter, then words around it. Scripts written without spaces
  // have no dictionary here: each Han or kana sign is its own word.
  const EXTEND='[\\p{M}\\p{Emoji_Modifier}\\u200C\\uFE0F\\u20E3\\u{E0020}-\\u{E007F}]';
  const GRAPHEME=`\\r\\n|\\p{Regional_Indicator}{2}|\\p{Extended_Pictographic}${EXTEND}*(?:\\u200D\\p{Extended_Pictographic}${EXTEND}*)*\\u200D?|[\\u1100-\\u115F]*(?:[\\uAC00-\\uD7A3]|[\\u1160-\\u11A7]+)[\\u1160-\\u11FF]*${EXTEND}*|[^](?:${EXTEND}|\\u200D)*`;
  const LETTER='(?:(?![\\p{Script=Han}\\p{Script=Hiragana}\\p{Script=Katakana}])[\\p{L}\\p{N}\\p{M}_])';
  const PIECES={
    grapheme:GRAPHEME,
    word:`${LETTER}+(?:['’.:·,]${LETTER}+)*|[^\\S\\r\\n]+|${GRAPHEME}`,
    sentence:'(?:[^.!?。！？\\r\\n]|[.!?]+(?=[^\\s.!?。！？"\'”’)\\]]))*(?:\\r\\n|[\\r\\n]|[.!?]+["\'”’)\\]]*(?:\\s+|$)|[.!?。！？]+["\'”’)\\]]*\\s*|$)',
  };
  const WORDLIKE=/[\p{L}\p{N}]/u;
  class Segments{
    #text;#kind;
    constructor(text,kind){this.#text=text;this.#kind=kind;}
    *[Symbol.iterator](){
      const text=this.#text,kind=this.#kind,piece=new RegExp(PIECES[kind],'uy');
      for(let index=0;index<text.length;){
        piece.lastIndex=index;
        const segment=piece.exec(text)?.[0] || text[index];
        yield {segment,index,input:text,...(kind==='word'?{isWordLike:WORDLIKE.test(segment)}:{})};
        index+=segment.length;
      }
    }
    containing(at){
      at=Math.trunc(Number(at)) || 0;
      if(at<0 || at>=this.#text.length)return undefined;
      for(const part of this)if(at<part.index+part.segment.length)return part;
    }
  }
  class Segmenter{
    #o;
    constructor(locales,settings){
      const s=options(settings);
      this.#o={locale:resolve(locales),granularity:choice(s,'granularity',['grapheme','word','sentence'],'grapheme')};
    }
    segment(text){return new Segments(String(text),this.#o.granularity);}
    resolvedOptions(){return {...this.#o};}
  }
  define(Segmenter,'Segmenter');

  const strip=text=>text.normalize('NFD').replace(/[̀-ͯ]/g,'').replace(/đ/g,'d').replace(/Đ/g,'D');
  class Collator{
    #o;#bound;
    constructor(locales,settings){
      const s=options(settings);
      this.#o={locale:resolve(locales),usage:choice(s,'usage',['sort','search'],'sort'),sensitivity:choice(s,'sensitivity',['base','accent','case','variant'],'variant'),
        ignorePunctuation:Boolean(s.ignorePunctuation),collation:'default',numeric:Boolean(s.numeric),caseFirst:choice(s,'caseFirst',['upper','lower','false'],'false')};
      this.#bound=(a,b)=>this.#compare(String(a),String(b));
    }
    get compare(){return this.#bound;}
    resolvedOptions(){return {...this.#o};}
    #compare(a,b){
      const o=this.#o,order=(x,y)=>x<y?-1:x>y?1:0;
      if(o.ignorePunctuation){a=a.replace(/[\p{P}\s]/gu,'');b=b.replace(/[\p{P}\s]/gu,'');}
      const x=strip(a).toLowerCase(),y=strip(b).toLowerCase();
      let result=0;
      if(o.numeric){
        const left=x.match(/\d+|\D+/g)??[],right=y.match(/\d+|\D+/g)??[];
        for(let i=0;!result && i<Math.min(left.length,right.length);i++){
          const p=left[i],q=right[i];
          if(/^\d/.test(p) && /^\d/.test(q)){
            const m=p.replace(/^0+(?=\d)/,''),n=q.replace(/^0+(?=\d)/,'');
            result=m.length-n.length || order(m,n);
          }else result=order(p,q);
        }
        result=Math.sign(result || left.length-right.length);
      }else result=order(x,y);
      if(result)return result;
      if(o.sensitivity==='accent' || o.sensitivity==='variant')result=order(a.normalize('NFD').toLowerCase(),b.normalize('NFD').toLowerCase());
      if(!result && (o.sensitivity==='case' || o.sensitivity==='variant')){
        // Lowercase sorts first unless asked otherwise.
        const p=strip(a),q=strip(b);result=o.caseFirst==='upper'?order(p,q):order(q,p);
      }
      return result;
    }
  }
  define(Collator,'Collator');

  // ECMA-402 lets these three be called without `new`.
  const callable=constructor=>new Proxy(constructor,{apply:(target,_,args)=>new target(...args)});
  const Intl={};
  const hide=(target,name,value)=>Object.defineProperty(target,name,{value,writable:true,configurable:true,enumerable:false});
  for(const [name,constructor] of Object.entries({NumberFormat,DateTimeFormat,Collator})){
    const exposed=callable(constructor);hide(constructor.prototype,'constructor',exposed);hide(Intl,name,exposed);
  }
  for(const [name,constructor] of Object.entries({PluralRules,RelativeTimeFormat,ListFormat,DisplayNames,Segmenter,Locale}))hide(Intl,name,constructor);
  hide(Intl,'getCanonicalLocales',function getCanonicalLocales(locales){return canonicalList(locales);});
  hide(Intl,'supportedValuesOf',function supportedValuesOf(key){
    key=String(key);
    if(key==='timeZone')return Object.keys(zoneData().names).filter(zone=>zone.includes('/') && !zone.startsWith('Etc/')).concat('UTC').sort();
    const values={calendar:['gregory'],collation:['default'],currency:Object.keys(SYMBOLS),numberingSystem:['latn'],unit:['byte','day','hour','kilometer','minute','percent','second']}[key];
    if(!Array.isArray(values))throw new RangeError(`Invalid key : ${key.slice(0,64)}`);
    return values.sort();
  });
  Object.defineProperty(Intl,Symbol.toStringTag,{value:'Intl',configurable:true});
  hide(globalThis,'Intl',Intl);

  hide(Number.prototype,'toLocaleString',function toLocaleString(locales,settings){return new NumberFormat(locales,settings).format(Number.prototype.valueOf.call(this));});
  hide(BigInt.prototype,'toLocaleString',function toLocaleString(locales,settings){return new NumberFormat(locales,settings).format(BigInt.prototype.valueOf.call(this));});
  for(const [name,defaults] of [['toLocaleString','all'],['toLocaleDateString','date'],['toLocaleTimeString','time']]){
    hide(Date.prototype,name,{[name](locales,settings){
      const time=Date.prototype.getTime.call(this);
      return Number.isNaN(time)?'Invalid Date':new DateTimeFormat(locales,settings,defaults).format(time);
    }}[name]);
  }
  hide(String.prototype,'localeCompare',function localeCompare(other,locales,settings){return new Collator(locales,settings).compare(String(this),String(other));});
})
