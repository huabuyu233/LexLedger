"""Build offline IPA tables. Only the two licensed source files are input."""
from pathlib import Path
from collections import defaultdict
from hashlib import sha256
import gzip
import re

ROOT = Path(__file__).resolve().parents[1]
INPUT = ROOT / '.local/sources'
OUT = ROOT / 'lexicons'
OUT.mkdir(exist_ok=True)

def checked(file, digest):
    data = (INPUT / file).read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f'Unrecognized {file}. Check its version and license before changing the pin.')
    return data.decode('utf8').splitlines()

def write_table(name, header, rows):
    with (OUT / name).open('wb') as raw, gzip.GzipFile(fileobj=raw, mode='wb', filename='',mtime=0) as f:
        f.write(('\t'.join(header)+'\n').encode())
        for row in rows:
            if len(row)!=len(header) or any(re.search(r'[\r\n\t]', v) for v in row):
                raise ValueError(row)
            f.write(('\t'.join(row)+'\n').encode())

US = dict(zip('AA AE AH AO AW AY EH ER EY IH IY OW OY UH UW'.split(),
              'ɑː æ ʌ ɔː aʊ aɪ ɛ ɝ eɪ ɪ iː oʊ ɔɪ ʊ uː'.split()))
CONS = dict(zip('B CH D DH F G HH JH K L M N NG P R S SH T TH V W Y Z ZH'.split(),
                'b tʃ d ð f ɡ h dʒ k l m n ŋ p r s ʃ t θ v w j z ʒ'.split()))
GB = dict(zip('a aj aw e ej i iː ɐ ɑ ɑː ɒ ɒː ɔj ə əw ɛ ɛː ɜ ɜː ɪ ʉ ʉː ʊ'.split(),
              'æ aɪ aʊ e eɪ i iː ʌ ɑ ɑː ɒ ɔː ɔɪ ə əʊ e eə ɜ ɜː ɪ u uː ʊ'.split()))
NORMAL = {'ɫ':'l','ʎ':'l','ɲ':'n','c':'k','ɟ':'ɡ','ç':'h','ɹ':'r','d̪':'ð','t̪':'θ','ʔ':'t'}
ONSETS = set('bl br bj dr dw dj fl fr fj ɡl ɡr ɡw ɡj hj kl kr kw kj mj nj pl pr pj sl sm sn sp st sk sw sj tr tw tj vj θr ʃr spl spr str skr skw skj spj stj'.split())

def mark(phones, stress):
    """Move vowel-level stress before the longest plausible onset."""
    out = [p for p,_ in phones]
    nuclei = [i for i,(_,v) in enumerate(phones) if v]
    if len(nuclei)>1:
        for n,idx in reversed(list(enumerate(nuclei))):
            if n>=len(stress) or stress[n] not in '12':
                continue
            left=nuclei[n-1]+1 if n else 0
            start=idx
            while start>left and (start==idx or ''.join(out[start-1:idx]) in ONSETS):
                if out[start-1]=='ŋ': break
                start-=1
            out[start]=('ˈ' if stress[n]=='1' else 'ˌ')+out[start]
    return ''.join(out)

def american(raw):
    phones=[]
    stress=[]
    for i,s in enumerate(raw):
        if s[-1].isdigit():
            key=s[:-1]
            v=US[key]
            if s=='AH0': v='ə'
            if s=='ER0': v='ɚ'
            if s=='IY0': v='i'
            if s=='UW0': v='u'
            if raw[i+1:i+2]==['R']:
                v={'ɛ':'ɛ','iː':'ɪ','ɔː':'ɔ','ɑː':'ɑ'}.get(v,v)
            phones.append((v,True))
            stress.append(s[-1])
        else:
            phones.append((CONS[s],False))
    return phones,stress

def british(raw):
    result=[]
    for i,s in enumerate(raw):
        if s in GB:
            result.append((GB[s],True))
        elif s.endswith('̩'):
            result.extend([('ə',True),(NORMAL.get(s[0],s[0]),False)])
        else:
            con = s.rstrip('ʲʷʰ')
            result.append((NORMAL.get(con,con),False))
            if (s.endswith('ʲ') or con in 'ɲʎcɟç') and raw[i+1:i+2] in (['ʉː'],['ʉ'],['ʊ']):
                result.append(('j',False))
    return result

def estimate(phones, to_gb):
    """Limited broad accent conversion, never presented as a sourced transcription."""
    result=[]
    for i,(p,v) in enumerate(phones):
        if to_gb:
            if p=='r' and i and phones[i-1][1] and (i+1==len(phones) or not phones[i+1][1]):
                prev=result[-1][0]
                result[-1]=({'ɑ':'ɑː','ɔ':'ɔː','ɛ':'eə','ɪ':'ɪə','ʊ':'ʊə'}.get(prev,prev),True)
                continue
            p={'ɚ':'ə','ɝ':'ɜː','ɑː':'ɒ','oʊ':'əʊ','ɛ':'e'}.get(p,p)
        else:
            p={'əʊ':'oʊ','ɒ':'ɑː','e':'ɛ','ɜː':'ɝ','eə':'ɛr'}.get(p,p)
        result.append((p,v))
    return result

# Original editorial corrections for common variants and ambiguous stress.
# Each value is (US, UK); alternatives remain accessible in word details.
EDIT = {
 'the':('ðə|ðiː','ðə|ðiː'), 'an':('æn|ən','æn|ən'), 'and':('ænd|ənd','ænd|ənd'),
 'for':('fɔr|fɚ','fɔː|fə'), 'have':('hæv|həv','hæv|həv'), 'of':('ʌv|əv','ɒv|əv'),
 'was':('wʌz|wəz','wɒz|wəz'), 'can':('kæn|kən','kæn|kən'), 'to':('tuː|tə','tuː|tə'),
 'from':('frʌm|frəm','frɒm|frəm'), 'as':('æz|əz','æz|əz'), 'is':('ɪz','ɪz'),
 'what':('wʌt','wɒt'), 'use':('juːz|juːs','juːz|juːs'), 'house':('haʊs|haʊz','haʊs|haʊz'),
 'take off':('teɪk ˈɔf','teɪk ˈɒf'), 'keep in mind':('kiːp ɪn ˈmaɪnd','kiːp ɪn ˈmaɪnd'),

 'are':('ɑr|ɚ','ɑː|ə'), 'against':('əˈɡenst','əˈɡenst|əˈɡeɪnst'),
 'actual':('ˈæktʃuəl','ˈæktʃuəl'), 'hospital':('ˈhɑːspɪtəl','ˈhɒspɪtəl'),
 'intelligence':('ɪnˈtelɪdʒəns','ɪnˈtelɪdʒəns'), 'abandon':('əˈbændən','əˈbændən'),
 'abandonment':('əˈbændənmənt','əˈbændənmənt'),
 'apple':('ˈæpəl','ˈæpəl'), 'deny':('dɪˈnaɪ','dɪˈnaɪ'), 'teacher':('ˈtiːtʃɚ','ˈtiːtʃə'),
 'computer':('kəmˈpjuːtɚ','kəmˈpjuːtə'), 'monetary':('ˈmɑːnəteri','ˈmʌnɪtri'),
 'novel':('ˈnɑːvəl','ˈnɒvəl'), 'yield':('jiːld','jiːld'), 'concept':('ˈkɑːnsept','ˈkɒnsept'),
 'pathetic':('pəˈθetɪk','pəˈθetɪk'), 'inhabit':('ɪnˈhæbɪt','ɪnˈhæbɪt'),
 'fatal':('ˈfeɪtəl','ˈfeɪtəl'), 'contemporary':('kənˈtempəreri','kənˈtemprəri'),

 'water':('ˈwɔtɚ','ˈwɔːtə'), 'tomato':('təˈmeɪtoʊ','təˈmɑːtəʊ'),
 'schedule':('ˈskedʒuːl','ˈʃedjuːl'), 'advertisement':('ˌædvɚˈtaɪzmənt','ədˈvɜːtɪsmənt'),
 'record':('ˈrekɚd|rɪˈkɔrd','ˈrekɔːd|rɪˈkɔːd'), 'read':('riːd|red','riːd|red'),
 'lead':('liːd|led','liːd|led'), 'live':('lɪv|laɪv','lɪv|laɪv'),
 'class':('klæs','klɑːs'), 'bath':('bæθ','bɑːθ'), 'dance':('dæns','dɑːns'),
 'after':('ˈæftɚ','ˈɑːftə'), 'fast':('fæst','fɑːst'), 'car':('kɑr','kɑː'),
 'vitamin':('ˈvaɪtəmɪn','ˈvɪtəmɪn'), 'banana':('bəˈnænə','bəˈnɑːnə'),
 'zebra':('ˈziːbrə','ˈzebrə'), 'privacy':('ˈpraɪvəsi','ˈprɪvəsi'),
 'new':('nuː','njuː'), 'tune':('tuːn','tjuːn'), 'student':('ˈstuːdənt','ˈstjuːdənt'),
 'laboratory':('ˈlæbrəˌtɔri','ləˈbɒrətri'), 'garage':('ɡəˈrɑːʒ','ˈɡærɑːʒ|ˈɡærɪdʒ'),
 'either':('ˈiːðɚ|ˈaɪðɚ','ˈaɪðə|ˈiːðə'), 'herb':('ɝb','hɜːb'),
 'mobile':('ˈmoʊbəl','ˈməʊbaɪl'), 'dictionary':('ˈdɪkʃəˌneri','ˈdɪkʃənəri'),
 'example':('ɪɡˈzæmpəl','ɪɡˈzɑːmpəl'), 'english':('ˈɪŋɡlɪʃ','ˈɪŋɡlɪʃ'),
 'route':('ruːt|raʊt','ruːt'), 'progress':('ˈprɑːɡres|prəˈɡres','ˈprəʊɡres|prəˈɡres'),
 'address':('ˈædres|əˈdres','əˈdres'), 'wind':('wɪnd|waɪnd','wɪnd|waɪnd'),
 'research':('ˈriːsɝtʃ|rɪˈsɝtʃ','rɪˈsɜːtʃ'), 'invalid':('ɪnˈvælɪd|ˈɪnvəlɪd','ɪnˈvælɪd|ˈɪnvəlɪd'),
 'ambition':('æmˈbɪʃən','æmˈbɪʃən'), 'ability':('əˈbɪləti','əˈbɪləti'),
}

def build():
    us=defaultdict(list)
    gb=defaultdict(list)
    for line in checked('cmu.dict','81917843c7f44ce2b094ac63873c2c7a4cf802040792c455ba3ca406891c3d22'):
        word,*raw=line.partition('#')[0].split()
        key=re.sub(r'\(\d+\)$','',word)
        if re.fullmatch("[a-z][a-z'.-]*",key):
            us[key].append(american(raw))
    for line in checked('uk-prob.dict','a4104e3ef5f98eb86baa11b032da77059dc6180227ddbca31a0c6fa3d5c1802c'):
        key,*weights,data=line.split('\t')
        prob=weights[0] if weights else '1'
        if not re.fullmatch("[a-z][a-z'.-]*",key) or data=='spn':continue
        score=float(prob)-sum(0.65 for s in data.split() if s in ('ʔ','d̪','t̪') or s.endswith('̩'))
        gb[key].append((score,british(data.split())))
    for line in (OUT/'editorial.tsv').read_text(encoding='utf-8-sig').splitlines()[1:]:
        key,am,br=line.split('\t')
        EDIT[key]=(am.replace(' ',''),br.replace(' ',''))
    keys=set(us)|set(gb)|set(EDIT)
    for w in sorted(keys):
        # Only use a spelling alias when the source has the alternate headword.
        aliases=[re.sub(a,b,w) for a,b in [('isation','ization'),('is(e[ds]?|ing)$',r'iz\1'),('our(s?)$',r'or\1'),('yse$','yze'),('re$','er')]]
        alias={'artefact':'artifact','enrol':'enroll','judgement':'judgment','programme':'program','licence':'license','defence':'defense'}.get(w)
        if alias: aliases.insert(0,alias)
        variants=us.get(w) or next((us[k] for k in aliases if k in us and len(w)>5),[])
        british_forms=sorted(gb.get(w,[]),key=lambda x:-x[0])
        if w in EDIT:
            yield w,*EDIT[w],'edit','edit'
            continue
        am=list(dict.fromkeys(mark(p,s) for p,s in variants))
        us_src='cmu' if w in us else 'alias'
        gb_src='mfa'
        if british_forms:
            phones=british_forms[0][1]
            # MFA has no lexical stress. Reuse CMU stress only for matched syllable counts.
            n=sum(v for _,v in phones)
            stress=next((s for _,s in variants if len(s)==n),[])
            uk=mark(phones,stress)
            if not am:
                am=[mark(estimate(phones,False),[])]
                us_src='rule'
        else:
            p,s=variants[0]
            uk=mark(estimate(p,True),s)
            gb_src='rule'
        yield w,'|'.join(am),uk,us_src,gb_src

if __name__=='__main__':
    write_table('phonetics.tsv.gz',['key','us','uk','us_source','uk_source'],build())
