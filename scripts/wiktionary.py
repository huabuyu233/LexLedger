"""Build the *separately licensed* CC BY-SA 4.0 supplement from zh Wiktionary."""
import ctypes
from hashlib import sha256
from collections import defaultdict
import gzip
import json
import re
from unicodedata import normalize
from phonetics import INPUT, write_table

# Use the installed Windows Chinese locale, without changing any system settings.
def simplified(text):
    buf=ctypes.create_unicode_buffer(2*len(text)+10)
    if not ctypes.windll.kernel32.LCMapStringW(0x0804,0x02000000,text,-1,buf,len(buf)):
        raise OSError("Simplified Chinese conversion failed")
    return buf.value

POS={'noun':'n.', 'verb':'v.', 'adj':'adj.', 'adv':'adv.', 'pron':'pron.', 'prep':'prep.',
     'conj':'conj.', 'num':'num.', 'intj':'int.', 'det':'det.', 'article':'art.', 'name':'专名'}
EXCLUDE={'obsolete','archaic','misspelling','dated','vulgar','offensive','nonstandard','eye-dialect'}
def extract(path):
    entries=defaultdict(lambda:[{}, {}, []])
    with gzip.open(path,'rb') as f:
        for row in f:
            if b'"lang_code": "en"' not in row:continue
            data=json.loads(row)
            if data.get('lang_code')!='en': continue
            word=normalize('NFC',data.get('word','')).strip()
            if not re.fullmatch(r"[A-Za-z][A-Za-z'. -]{0,65}",word):continue
            if data.get('pos') in {'suffix','prefix','symbol','character','infix','affix'}:continue
            us,uk,glosses=entries[word]
            for sound in data.get('sounds',[]):
                ipa=sound.get('ipa','')
                if not re.fullmatch(r'/[^/,\s{}#0-9:=]{1,58}/',ipa):continue
                tags=set(sound.get('tags',[]))
                raw=set(re.split('[,，]',','.join(sound.get('raw_tags',[]))))
                if tags & EXCLUDE or any(re.search('方言|過時|口語|過去|舊式|罕見|舊時',t) for t in raw):continue
                # Never treat unlabelled, Canadian or Australian IPA as British or American.
                for bucket,standard,region,std_zh,region_zh in [
                    (uk,'Received-Pronunciation','UK','標準英音','英國'),
                    (us,'General-American','US','通用美式','美國')]:
                    if standard in tags or std_zh in raw: rank=0
                    elif region in tags or region_zh in raw: rank=1
                    else:continue
                    ipa_clean=ipa[1:-1].replace('͡','').replace('ɹ','r').replace('.','')
                    if ipa_clean and not re.search(r'[|\[\]\\]',ipa_clean):
                        bucket[ipa_clean]=min(rank,bucket.get(ipa_clean,2))
            for sense in data.get('senses',[]):
                if EXCLUDE.intersection(sense.get('tags',[])):continue
                for gloss in sense.get('glosses',[]):
                    if not re.search('[一-龥]',gloss) or re.search(r'[{}\[\]=#<>|\n]|https?:|例句|請見|請參見|需要翻|版權|copyright|维基|維基',gloss):continue
                    gloss=' '.join(gloss.split()).strip('：:；;，。 ')
                    if not gloss or len(gloss)>55:continue
                    item=(POS.get(data.get('pos'),''),gloss)
                    if item not in glosses and len(glosses)<5:glosses.append(item)
    for word,(us,uk,glosses) in sorted(entries.items()):
        def selected(d):
            return '|'.join(sorted(d,key=d.get)[:3])
        gloss='；'.join(dict.fromkeys((p+' '+g).strip() for p,g in glosses))
        if us or uk or gloss:
            yield word,selected(us),selected(uk),simplified(gloss) if gloss else ''

if __name__=='__main__':
    if sha256((INPUT/'zh-extract.jsonl.gz').read_bytes()).hexdigest()!='30f175aa641b204c43755e942a6e97d38cf5e93d7815ce1e2475e68c068b82c0':
        raise ValueError('New dump detected. Review attribution, terms and data before updating the pin.')
    write_table('wiktionary.tsv.gz',['title','us','uk','zh'],extract(INPUT/'zh-extract.jsonl.gz'))
