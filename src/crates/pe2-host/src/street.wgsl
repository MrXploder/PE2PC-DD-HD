// Presentation-only weather, in 960 x 720 reference coordinates.
@group(0) @binding(3) var plate: texture_2d<f32>;
fn ground_color(uv:vec2<f32>)->vec3<f32>{
    return textureSampleLevel(plate,smp,uv,0.0).rgb;
}
fn oval_mask(p:vec2<f32>, center:vec2<f32>, radii:vec2<f32>)->f32{
    let d=(p-center)/radii;
    return 1.0-smoothstep(0.45,1.0,dot(d,d));
}
fn sky_blue(c:vec3<f32>)->f32{
    return smoothstep(0.068,0.16,c.b-c.r)*smoothstep(0.022,0.088,c.b-c.g);
}
fn street_weather(uv:vec2<f32>, color:vec3<f32>, clock:f32)->vec3<f32>{
    let scale=vec2<f32>(960.0,720.0);
    let p=uv*scale;
    if ((p.y>=297.0 && p.y<=424.0) || p.x<60.0 || (p.x<300.0 && p.y<125.0) || p.x>914.0) {return color;}
    let base=ground_color(uv);
    // Compare before display grading. Occluders and fades keep their own pixels.
    let delta=abs(textureSampleLevel(frame,smp,uv,0.0).rgb-base);
    let visible=1.0-smoothstep(0.009,0.048,max(delta.x,max(delta.y,delta.z)));
    if (visible<0.001){return color;}
    let t=clock;
    let wind=t*1.65+0.95*sin(t*0.61)+0.53*sin(t*0.26);
    let gust=0.5+0.5*sin(t*0.73+0.7*sin(t*0.42));
    var c=color;
    if(p.y<303.0){
        // Advect the cloud detail only within blue sky, away from cables and horizon.
        let sky=sky_blue(base)*(1.0-smoothstep(262.0,297.0,p.y));
        if (sky>0.001){
            let shift=vec2<f32>(wind*2.6,wind*0.31);
            let q=vec2<f32>(308.,45.)+vec2<f32>(218.,210.)*
                (1.0-abs(fract((p-shift)/vec2<f32>(436.,420.))*2.0-1.0));
            let layer=ground_color(q/scale);
            let light=dot(layer,vec3<f32>(0.24,0.66,0.10));
            let drift=vec2<f32>(6.0*sin(t*0.29+p.y*0.011),1.4*sin(t*0.47+p.x*0.007));
            let moved=ground_color((p-drift)/scale);
            c+=sky*(0.67*sky_blue(moved)*(moved-base)*gain+vec3<f32>((light-0.39)*0.31));
        }
    }
    let ground=smoothstep(424.,454.,p.y)*(1.-smoothstep(527.,569.,p.x-1.8*(p.y-435.)))*
               smoothstep(111.,158.,p.x+0.32*(p.y-458.));
    if(ground>0.001){
        let u=fract((p.x-wind*42.)/790.+0.43);
        let axis=514.+36.*sin(u*6.283+t*0.6)+11.*sin(p.x*0.029-t*1.8);
        let cells=vec2<f32>((p.x-wind*57.)/41.,(p.y+7.*sin(t*2.+floor((p.x-wind*57.)/41.)))/29.);
        let seed=fract(sin(dot(floor(cells),vec2<f32>(13.13,41.37)))*7321.31);
        let grain=oval_mask(fract(cells),vec2<f32>(0.17+seed*0.66,0.21+fract(seed*7.)*0.59),vec2<f32>(0.032,0.028));
        let opacity=ground*(0.22+0.78*gust)*grain*0.45*(1.-smoothstep(75.,149.,abs(p.y-axis)));
        c=mix(c,vec3<f32>(0.92,0.766,0.54),opacity);
    }
    return mix(color,c,visible);
}
