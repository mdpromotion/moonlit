-- A paused decoder keeps the demuxer and seek index open across hover requests.
local opt={parent='',idle=8,embedded=0}
require('mp.options').read_options(opt,'preview')
local utils=require 'mp.utils'
local prefix=utils.join_path(os.getenv('TEMP') or '.', 'cinema-'..opt.parent..'-')
local current,exact,busy,slot=nil,false,true,0
local wanted,refine,expiry
local cache,order={},{}
local function publish(key,data)
    slot=1-slot
    local out=io.open(prefix..slot..'.bgra','wb')
    if not out then return end
    local ok=out:write(data)
    out:close()
    if not ok then return end
    local line=key..':'..slot..':'..(exact and '1' or '0')
    if opt.embedded==1 then
        mp.commandv('script-message','moonlit-event',line)
        return
    end
    local info=io.open(prefix..'ready','w')
    if info then info:write(line);info:close() end
end
local function seek(key,accurate)
    current,exact,busy=key,accurate,true
    mp.commandv('seek',key,accurate and 'absolute+exact' or 'absolute+keyframes')
end
local function dispatch()
    if not wanted or busy then return end
    if cache[wanted] then
        current,exact=wanted,true
        publish(current,cache[current])
    else
        seek(wanted,false)
    end
end
local function request(key)
    if refine then refine:kill();refine=nil end
    if expiry then expiry:kill();expiry=nil end
    wanted=key:match('^%d+$')
    if not wanted then
        expiry=mp.add_timeout(opt.idle,function() mp.commandv('quit') end)
    elseif busy and exact and not cache[wanted] then
        seek(wanted,false)
    else
        dispatch()
    end
end
mp.register_event('playback-restart',function()
    busy=false
    if not wanted then return end
    if wanted~=current then dispatch();return end
    if not exact then
        refine=mp.add_timeout(0.09,function()
            if wanted==current and not busy then seek(current,true) end
        end)
    end
    local frame=mp.command_native({'screenshot-raw','video','bgra'})
    if not frame or frame.format~='bgra' then return end
    if exact then
        if not cache[current] then order[#order+1]=current end
        cache[current]=frame.data
        if #order>math.min(48,math.floor(8*1024*1024/#frame.data)) then cache[table.remove(order,1)]=nil end
    end
    publish(current,frame.data)
end)
request('-')
if opt.embedded==1 then
    mp.register_script_message('moonlit-seek',request)
    mp.commandv('script-message','moonlit-event','ready')
else
    -- External mpv has no shared libmpv client.
    local previous
    mp.add_periodic_timer(0.04,function()
        local input=io.open(prefix..'request','r')
        if not input then mp.commandv('quit');return end
        local key=input:read('*l')
        input:close()
        if key and key~=previous then previous=key;request(key) end
    end)
end
