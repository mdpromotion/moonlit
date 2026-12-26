local function send(value)
    mp.commandv('script-message','moonlit-event','PC:'..value)
end
mp.register_event('file-loaded',function()
    send('preview:192')
    send('seek-preview:0')
    send('seek-preview:1')
end)
mp.register_script_message('moonlit-frame',function(line)
    if line:match('^1:[01]:1$') then
        send('exact:1')
        send('preview-stop:1')
    end
end)
mp.register_script_message('moonlit-preview-closed',function()
    mp.commandv('quit')
end)
mp.add_timeout(5,function() mp.commandv('quit') end)
